//! Type checking with TypeScript's own checker.
//!
//! Native TypeScript 7.1 checks a batch through its API, which answers with structured
//! diagnostics. Content-mapped inputs receive them in original coordinates. Plain generated
//! inputs use their language's mapping policy.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rsvelte_kernel::computation::database::{ArtifactRegistry, DocumentContext, Facet};
use rsvelte_kernel::computation::registry::Contribution;
use rsvelte_kernel::computation::task::{FinishTask, Part, TaskOutput};
use rsvelte_kernel::diagnostics::{Diagnostic, Finding};
use rsvelte_kernel::output::emitter::{Atom, Emitter, Mapping};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_content_mapper::declaration_beside;

use crate::type_checker::TypeChecker;

#[derive(Clone, Debug)]
pub struct Tsc {
    pub checker: TypeChecker,
    /// The project's tsconfig.json; the check extends it.
    pub tsconfig: Option<PathBuf>,
    /// How many checker processes share the documents. The checker's API checks with one
    /// thread, so by default a check that takes long enough takes more processes.
    pub processes: Option<std::num::NonZeroUsize>,
    /// What listing the project's files leaves for its check, which every clone shares.
    listed: Arc<std::sync::Mutex<Option<run::Listed>>>,
    /// The envs of the languages the listing names, which the check adds without their documents.
    languages: Arc<std::sync::Mutex<Vec<Arc<TypeScriptEnv>>>>,
}

impl Tsc {
    #[must_use]
    pub fn new(
        checker: TypeChecker,
        tsconfig: Option<PathBuf>,
        processes: Option<std::num::NonZeroUsize>,
    ) -> Self {
        Self {
            checker,
            tsconfig,
            processes,
            listed: Arc::default(),
            languages: Arc::default(),
        }
    }
}

/// A document as the type checker sees it: the [`Facet`] each language provides, so one [`Check`]
/// serves every language, and documents of several languages share one `tsc`.
#[derive(Debug)]
pub struct TypeScriptView;

impl Facet for TypeScriptView {
    /// `Err`: the document cannot be checked (it did not parse, or the projection does not handle
    /// one of its constructs yet), reported as is.
    type Output = Result<TypeScriptDocument, Diagnostic>;

    const NAME: &'static str = "ts.view";
}

#[derive(Debug)]
pub enum TypeScriptDocument {
    /// Not type-checked: a document of another language that the projection reads as
    /// JavaScript it does not cover, so always JavaScript. Its findings are empty.
    Unchecked {
        /// The language's env, which the document's stand-in brings into the run.
        env: Option<Arc<TypeScriptEnv>>,
    },
    /// A document the language's own parser rejects: svelte-check reports only that error, with
    /// the code `-1`, instead of type checking.
    Rejected {
        message: String,
        span: Span,
        /// Whether the upstream checker reads the document as JavaScript, by its script elements.
        javascript: bool,
        /// The language's env, which the document's stand-in brings into the run.
        env: Option<Arc<TypeScriptEnv>>,
    },
    Checked(Arc<CheckedDocument>),
}

/// A document the checker reads, shared by its facet and the run that checks it.
#[derive(Debug)]
pub struct CheckedDocument {
    /// The generated TypeScript and its mappings.
    pub projection: Arc<Emitter>,
    pub map_back: MapBack,
    pub env: Arc<TypeScriptEnv>,
    /// The extension the checker reads a content-mapped projection as, such as `.ts`.
    pub extension: &'static str,
    /// Each module the document imports.
    pub imports: Vec<Import>,
    /// Each Svelte store by its name's range, with where the component reads `$store`:
    /// svelte-check reports a store that is no store at each of those reads.
    pub store_reads: Vec<(Span, Vec<Span>)>,
    /// The findings svelte-check hides.
    pub hidden: Vec<Hidden>,
    /// Whether a finding with no source range is dropped, as svelte-check drops it, instead of
    /// refusing the document: only where the projection writes svelte2tsx's own code.
    pub drops_unmapped: bool,
    /// The types svelte2tsx's `upsertKitFile` inserts into a `SvelteKit` file: each one's range in
    /// the projection, then the source range svelte-check reports a finding in it at.
    pub inserted: Vec<(Span, Span)>,
    /// Each component's start tag, in order, with the name svelte-check moves a missing prop to.
    pub component_tags: Vec<(Span, Span)>,
}

/// A module specifier a document imports, by its string literal's range, with the names the
/// import binds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub at: Span,
    pub specifier: String,
    pub names: Vec<String>,
    /// The exports the import names, such as `a` of `{ a as b }`.
    pub imported: Vec<String>,
    /// Whether it is the name of a `declare module "…"` that augments the module.
    pub augments: bool,
    /// The `@ts-ignore` or `@ts-expect-error` comment that silences the errors of its line.
    pub silenced: Option<Span>,
}

/// Findings svelte-check hides: of `codes`, or of any code when it is empty, that start in `at`
/// and, when `whole`, end in it too; both ends count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hidden {
    pub codes: &'static [u32],
    pub at: Span,
    pub whole: bool,
}

/// What a language adds to the checked project besides its documents.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct TypeScriptEnv {
    pub mapped_extension: Option<&'static str>,
    pub content_mapper: Option<PathBuf>,
    /// Declaration files written beside the generated ones, by name.
    pub declarations: Vec<(&'static str, &'static str)>,
    /// Existing declaration files to include.
    pub include: Vec<PathBuf>,
    /// `compilerOptions.paths` entries: module specifier → file.
    pub paths: Vec<(String, PathBuf)>,
    /// Existing files the checker reads with this text instead, as the language's own checker
    /// reads them.
    pub replaced: Vec<(PathBuf, String)>,
    /// Suffixes, such as `.svelte`, that an import of `x<suffix>` also reaches as the script
    /// `x<suffix>.ts` when no such document exists, as the language's own checker resolves it.
    pub script_modules: Vec<&'static str>,
    /// The extensions, such as `.svelte`, whose files an import reads by the declaration beside
    /// them, such as `C.svelte.d.ts`, as the language's own checker resolves it.
    pub declared: Vec<&'static str>,
    /// What the language's own checker appends to TypeScript's message of a code that contains a
    /// text (`""` for any message), by the code and the text.
    pub notes: Vec<((u32, &'static str), &'static str)>,
    /// How the run reads the text of a file of a mapped extension.
    pub readers: Vec<FileReader>,
}

/// How the run reads the text of a file of a language, which need be no document, such as a
/// component of a package.
#[derive(Clone, Copy, Debug)]
pub struct FileReader {
    pub extension: &'static str,
    /// Whether the language's own checker reads the file as JavaScript.
    pub is_javascript: fn(&str) -> bool,
    /// The modules its scripts name.
    pub imports: fn(&str) -> Vec<Import>,
    /// The names it exports but the default.
    pub exports: fn(&str) -> Vec<String>,
}

/// An extension has one reader.
impl PartialEq for FileReader {
    fn eq(&self, other: &Self) -> bool {
        self.extension == other.extension
    }
}

impl Eq for FileReader {}

impl TypeScriptEnv {
    /// The reader of the file at `path`, if a language has one.
    pub(crate) fn reader(&self, path: &Path) -> Option<&FileReader> {
        let name = path.to_string_lossy();
        (self.readers.iter()).find(|reader| name.ends_with(reader.extension))
    }

    /// Whether an import of the file at `path` reads the declaration beside it instead.
    pub(crate) fn reads_declaration(&self, path: &Path) -> bool {
        let name = path.to_string_lossy();
        self.declared.iter().any(|e| name.ends_with(e)) && declaration_beside(path).is_some()
    }

    /// Adds `other`'s entries.
    ///
    /// # Errors
    ///
    /// A message naming a declaration file or module specifier the two environments define
    /// differently.
    pub(crate) fn merge(&mut self, other: &Self) -> Result<(), String> {
        if let Some(mapper) = &other.content_mapper {
            match &self.content_mapper {
                None => self.content_mapper = Some(mapper.clone()),
                Some(existing) if existing == mapper => {}
                Some(_) => {
                    return Err("languages require different content mapper executables".into());
                }
            }
        }
        merge_keyed(&mut self.declarations, &other.declarations, |name| {
            format!("two languages declare `{name}` differently")
        })?;
        merge_keyed(&mut self.paths, &other.paths, |specifier| {
            format!("two languages map `{specifier}` differently")
        })?;
        merge_keyed(&mut self.replaced, &other.replaced, |path| {
            format!("two languages replace {}", path.display())
        })?;
        merge_keyed(&mut self.notes, &other.notes, |(code, _)| {
            format!("two languages note TS{code} differently")
        })?;
        merge_set(&mut self.include, &other.include);
        merge_set(&mut self.script_modules, &other.script_modules);
        merge_set(&mut self.declared, &other.declared);
        merge_set(&mut self.readers, &other.readers);
        Ok(())
    }
}

/// Adds each entry of `other` whose key `own` lacks. An entry under a key `own` holds must equal
/// it, or the merge fails with `differs` of the key.
fn merge_keyed<K: PartialEq + Clone, V: PartialEq + Clone>(
    own: &mut Vec<(K, V)>,
    other: &[(K, V)],
    differs: impl Fn(&K) -> String,
) -> Result<(), String> {
    for (key, value) in other {
        match own.iter().find(|(held, _)| held == key) {
            None => own.push((key.clone(), value.clone())),
            Some((_, held)) if held == value => {}
            Some(_) => return Err(differs(key)),
        }
    }
    Ok(())
}

/// Adds each item of `other` that `own` lacks.
fn merge_set<T: PartialEq + Clone>(own: &mut Vec<T>, other: &[T]) {
    for item in other {
        if !own.contains(item) {
            own.push(item.clone());
        }
    }
}

/// How a host maps a generated range back to its document.
///
/// Plain generated inputs use this policy. Content-mapped inputs use native TypeScript's mapping.
/// `None` drops a generated finding with no original counterpart.
pub type MapBack = fn(&Emitter, Span) -> Option<Span>;

/// Type checking over matching documents whose plugins provide [`TypeScriptView`].
///
/// Each document is projected on its worker, then one `tsc` checks them all. Writes each document's
/// findings as svelte-check and vue-tsc report them (`json`, see `render_findings`).
#[derive(Debug)]
pub struct Check {
    pub identifier: &'static str,
    pub documents: Documents,
    /// `None`: a document that needs checking reports that the task is not configured.
    pub tsc: Option<Tsc>,
    /// What an import of a matching document that is not checked reads, as the upstream
    /// checker still resolves it. `None`: such a document is absent from the run.
    pub stand_in: Option<&'static str>,
    /// Documents the run passes to the checker as they are, unchecked, so imports of them
    /// resolve as on the disk.
    pub imported: Option<fn(&Document) -> bool>,
    /// Whether the check reports each document's [`LanguageDiagnostics`], as svelte-check
    /// reports its compiler's. A check of one language's TypeScript findings does not.
    pub languages: bool,
}

/// The languages whose documents the checker reads through a content mapper, so a project check
/// can ask the checker for their files. The language's own plugin adds itself.
#[derive(Debug)]
pub struct MappedLanguages;

impl Contribution for MappedLanguages {
    type Item = MappedLanguage;
}

#[derive(Debug, Clone)]
pub struct MappedLanguage {
    /// Such as `.svelte`.
    pub extension: &'static str,
    /// The executable that serves the language's projections.
    pub content_mapper: PathBuf,
    /// What the language adds to the project, with or without a document of it.
    pub env: Option<Arc<TypeScriptEnv>>,
}

/// The checker each configured check runs, so a host can serve its projects in an editor with
/// the checker the check uses.
#[derive(Debug)]
pub struct TypeCheckers;

impl Contribution for TypeCheckers {
    type Item = TypeChecker;
}

/// A document the run does not check but other documents may import.
struct StandInPart {
    path: String,
    stand_in: StandIn,
    env: Option<Arc<TypeScriptEnv>>,
}

/// What an import of a document reads when the document is not checked.
#[derive(Clone, Debug)]
pub struct StandIn {
    /// Such as the document's module-level exports.
    pub text: String,
    /// Whether the document is JavaScript the checker reads as TypeScript: the upstream checker
    /// reads it as JavaScript, which TypeScript can read as untyped, and the checker here reads
    /// its stand-in as TypeScript.
    pub javascript: bool,
}

/// What an import of a document reads when the document is not checked. `None`, or no provider:
/// the [`Check`]'s `stand_in`.
#[derive(Debug)]
pub struct TypeScriptStandIn;

impl Facet for TypeScriptStandIn {
    type Output = Option<String>;

    const NAME: &'static str = "ts.stand_in";
}

/// Which documents a [`Check`] checks.
#[derive(Debug, Clone, Copy)]
pub enum Documents {
    /// The documents of one language.
    Matching(fn(&Document) -> bool),
    /// Every document some plugin provides a [`TypeScriptView`] for, in one project.
    WithTypeScriptView,
}

#[derive(Debug)]
struct Prepared {
    path: String,
    source_text: String,
    /// Whether `source_text` is what the disk holds in the document's file.
    on_disk: bool,
    document: Arc<CheckedDocument>,
    /// The document's [`LanguageDiagnostics`] the check reports.
    language: Vec<Finding>,
}

impl FinishTask for Check {
    fn identifier(&self) -> &'static str {
        self.identifier
    }

    fn applies(&self, document: &Document, artifacts: &ArtifactRegistry) -> bool {
        let checked = match self.documents {
            Documents::Matching(matches) => matches(document),
            Documents::WithTypeScriptView => artifacts.provides::<TypeScriptView>(document),
        };
        checked || self.imported.is_some_and(|imported| imported(document))
    }

    fn prepare(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) -> Option<Part> {
        if self.tsc.is_some()
            && self
                .imported
                .is_some_and(|imported| imported(context.document))
        {
            return Some(Box::new(StandInPart {
                path: context.document.file_path().to_string_lossy().into_owned(),
                // Not JavaScript the checker reads as TypeScript: it reads the file as it is.
                stand_in: StandIn {
                    text: context.source_text().to_owned(),
                    javascript: false,
                },
                env: None,
            }));
        }
        self.part(context, out, self.tsc.is_some(), || self.workspace())
    }

    fn finish(&self, parts: Vec<Part>, outs: Vec<&mut TaskOutput>) {
        let tsc = self
            .tsc
            .as_ref()
            .expect("prepare returns parts only when configured");
        let mut docs: Vec<Prepared> = Vec::new();
        let mut checked_outs = Vec::new();
        let mut stand_ins = Vec::new();
        let mut envs = Vec::new();
        for (part, out) in parts.into_iter().zip(outs) {
            match part.downcast::<Prepared>() {
                Ok(d) => {
                    docs.push(*d);
                    checked_outs.push(out);
                }
                Err(part) => {
                    let s = part
                        .downcast::<StandInPart>()
                        .expect("parts are this task's");
                    stand_ins.push((s.path, s.stand_in));
                    envs.extend(s.env);
                }
            }
        }
        let outs = checked_outs;
        if docs.is_empty() {
            return;
        }
        let mut env = TypeScriptEnv::default();
        let mut merged: Vec<&Arc<TypeScriptEnv>> = Vec::new();
        // svelte-check adds its shims to a project without components too.
        let languages = tsc.languages();
        for own in (docs.iter().map(|d| &d.document.env))
            .chain(&envs)
            .chain(&languages)
        {
            if merged.iter().any(|e| Arc::ptr_eq(e, own)) {
                continue;
            }
            merged.push(own);
            if let Err(msg) = env.merge(own) {
                fail(outs, &msg);
                return;
            }
        }
        // A component of a package is no document, so a language without documents counts too.
        let mapped_extensions = merged
            .iter()
            .filter_map(|env| env.mapped_extension)
            .collect();
        check_projected(tsc, (&env, mapped_extensions), &docs, stand_ins, outs);
    }
}

fn fail(outs: Vec<&mut TaskOutput>, msg: &str) {
    for out in outs {
        out.diagnostics
            .push(Diagnostic::error("check_failed", msg, Span::new(0, 0)));
    }
}

/// Runs one `tsc` over every document's projection and writes each document's findings; a run
/// that fails is reported on every document.
fn check_projected(
    tsc: &Tsc,
    (env, mapped_extensions): (&TypeScriptEnv, BTreeSet<&'static str>),
    docs: &[Prepared],
    stand_ins: Vec<(String, StandIn)>,
    outs: Vec<&mut TaskOutput>,
) {
    let req = CheckRequest {
        stand_ins,
        mapped_extensions,
        documents: docs.iter().map(|d| d.path.clone()).collect(),
        mapped_files: docs
            .iter()
            .map(|d| {
                let bom = byte_order_mark(&d.source_text);
                let document = &d.document;
                document.env.mapped_extension.map(|_| ContentMappedInput {
                    source: d.source_text[bom as usize..].to_owned(),
                    generated_extension: document.extension,
                    mappings: document
                        .projection
                        .mappings
                        .iter()
                        .filter(|m| m.source_text >= bom)
                        .map(|m| Mapping {
                            source_text: m.source_text - bom,
                            ..*m
                        })
                        .collect(),
                    atoms: document
                        .projection
                        .atoms
                        .iter()
                        .filter(|a| a.original.start_offset >= bom)
                        .map(|a| Atom {
                            original: Span::new(
                                a.original.start_offset - bom,
                                a.original.end_offset - bom,
                            ),
                            ..*a
                        })
                        .collect(),
                })
            })
            .collect(),
        env,
        imports: (docs.iter())
            .map(|d| run::checked_imports(&d.document, &d.source_text))
            .collect(),
        files: docs
            .iter()
            .map(|d| d.document.projection.out.as_str())
            .collect(),
        // The checker reads a mapped document's source without its byte order mark, and any
        // other document's projection.
        on_disk: (docs.iter())
            .map(|d| {
                let read = match d.document.env.mapped_extension {
                    Some(_) => byte_order_mark(&d.source_text) == 0,
                    None => d.document.projection.out == d.source_text,
                };
                d.on_disk && read
            })
            .collect(),
    };
    let report = match tsc.check(&req) {
        Ok(report) => report,
        Err(msg) => {
            fail(outs, &msg);
            return;
        }
    };
    write_findings(docs, outs, report);
}

mod findings;
pub(crate) use findings::render_findings;
use findings::{byte_order_mark, write_findings};
pub use findings::{placement, reported_lines, write_report};

mod in_memory;
pub use in_memory::InMemory;

mod language;
pub use language::LanguageDiagnostics;

mod part;

mod run;
pub(crate) use run::{CheckRequest, ContentMappedInput, Report};

#[cfg(test)]
mod tests;
