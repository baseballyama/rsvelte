//! TS7016 for an import of a JavaScript document of another language, checked or not. The checker
//! reads every mapped document and stand-in as typed, so it never reports this itself, and loads
//! such a document where TypeScript would not load a JavaScript file; a probe asks whether the
//! project's options would report it for a plain JavaScript file.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::paths;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_api::{DiagnosticKind, Project, Session};

use super::TypeScriptDiagnostic;
use super::mapped::{normalized, write_no_mappers};
use crate::check::findings::byte_order_mark;
use crate::check::{CheckRequest, CheckedDocument, Import};

/// The extensions the checker reads a projection as JavaScript by.
const JAVASCRIPT: &[&str] = &[".js", ".jsx", ".mjs", ".cjs"];

/// The probe's name in the overlay, and the JavaScript file it imports, whose name differs, since
/// `./probe.js` would read `probe.ts`.
const PROBE: (&str, &str) = ("untyped-probe.ts", "untyped.js");
/// The probe of a JavaScript file a search of `node_modules` finds, and its package.
const PACKAGE_PROBE: (&str, &str) = ("untyped-package-probe.ts", "rsvelte-untyped-probe");
const PROBE_CONFIG: &str = ".rsvelte.untyped-probe.json";

/// `Could not find a declaration file for module '{0}'. '{1}' implicitly has an 'any' type.`
pub(super) const CODE: u32 = 7016;
/// `Invalid module name in augmentation. Module '{0}' resolves to an untyped module at '{1}',
/// which cannot be augmented.`
const AUGMENTATION: u32 = 2665;
/// `Parameter '{0}' implicitly has an '{1}' type.`
const IMPLICIT_ANY: u32 = 7006;

/// An import as the run reads it.
#[derive(Debug)]
pub(crate) struct CheckedImport {
    /// `at` in the document's own coordinates: original for a content-mapped document, generated
    /// otherwise, as a finding's span is.
    pub import: Import,
    /// Where the checker reads the specifier, in UTF-16 code units of the projection.
    pub position: u32,
}

/// `document`'s imports as the run reads them; `source` is the document's text.
pub(crate) fn checked_imports(document: &CheckedDocument, source: &str) -> Vec<CheckedImport> {
    let projection = &document.projection;
    let bom = byte_order_mark(source);
    let mapped = document.env.mapped_extension.is_some();
    let mut located: Vec<(u32, Import)> = (document.imports.iter())
        .filter_map(|import| {
            // Inside the string literal, which the projection copies.
            let inside = projection.generated(import.at.start_offset + 1)?;
            let own = |span: Span, generated: u32| {
                if mapped {
                    let start = span.start_offset.checked_sub(bom)?;
                    Some(Span::new(start, span.end_offset - bom))
                } else {
                    Some(Span::new(generated, generated + span.len()))
                }
            };
            let silenced = import
                .silenced
                .and_then(|span| own(span, projection.generated(span.start_offset)?));
            let at = own(import.at, inside - 1)?;
            Some((
                inside,
                Import {
                    at,
                    silenced,
                    ..import.clone()
                },
            ))
        })
        .collect();
    located.sort_unstable_by_key(|&(inside, _)| inside);
    let mut units = 0;
    let mut from = 0;
    (located.into_iter())
        .map(|(inside, import)| {
            units += projection.out[from..inside as usize].encode_utf16().count() as u32;
            from = inside as usize;
            CheckedImport {
                import,
                position: units,
            }
        })
        .collect()
}

/// An import of a checked document that reads an untyped JavaScript document.
pub(super) struct UntypedImport<'a> {
    /// The importing document.
    pub file: usize,
    pub import: &'a Import,
    /// The document it reads, as the checker names it.
    pub module: PathBuf,
    /// Whether an ambient module declares it, so that TypeScript reports nothing of it.
    pub declared: bool,
}

impl UntypedImport<'_> {
    /// Whether a comment of the document silences what TypeScript reports for the import.
    pub(super) fn silenced(&self, req: &CheckRequest<'_>) -> bool {
        self.import.silenced.is_some() || directive(req.files[self.file]) == Some(false)
    }

    /// The TS7016 TypeScript reports for the import where an implicit `any` is an error.
    pub(super) fn finding(&self) -> Option<TypeScriptDiagnostic> {
        if self.declared || self.import.augments {
            return None;
        }
        let specifier = &self.import.specifier;
        let module = paths::typescript(&self.module);
        let message = format!(
            "Could not find a declaration file for module '{specifier}'. '{module}' implicitly has \
             an 'any' type."
        );
        Some(TypeScriptDiagnostic {
            file: self.file,
            code: CODE,
            message,
            span: Some(self.import.at),
            synthesized: None,
            syntactic: false,
        })
    }
}

/// `found` as TypeScript reports it of a module it does not load, where the checker reports an
/// augmentation of one of `untyped`.
pub(super) fn augmented(
    found: TypeScriptDiagnostic,
    untyped: &[UntypedImport<'_>],
) -> TypeScriptDiagnostic {
    if found.code != ONE_VALUE_AUGMENTED {
        return found;
    }
    let reads = |untyped: &&UntypedImport<'_>| {
        untyped.file == found.file && found.span == Some(untyped.import.at)
    };
    let Some(untyped) = untyped.iter().find(reads) else {
        return found;
    };
    let specifier = &untyped.import.specifier;
    let module = paths::typescript(&untyped.module);
    TypeScriptDiagnostic {
        code: AUGMENTATION,
        message: format!(
            "Invalid module name in augmentation. Module '{specifier}' resolves to an untyped \
             module at '{module}', which cannot be augmented."
        ),
        ..found
    }
}

/// The modules each import of document `file` reads, as the checker resolves them, in the order of
/// [`CheckRequest::imports`]; empty for one of the `javascript` documents whose errors TypeScript
/// does not report.
pub(super) fn modules(
    req: &CheckRequest<'_>,
    session: &mut Session,
    project: &Project,
    paths: &[PathBuf],
    file: usize,
    javascript: Option<&HashSet<PathBuf>>,
) -> Result<Vec<Option<PathBuf>>, String> {
    let imports = &req.imports[file];
    let path = &paths[file];
    let script = || {
        JAVASCRIPT
            .iter()
            .any(|extension| path.to_string_lossy().ends_with(extension))
    };
    if imports.is_empty()
        || javascript.is_some_and(|javascript| javascript.contains(path) || script())
            && !directive(req.files[file]).unwrap_or(project.check_javascript)
    {
        return Ok(Vec::new());
    }
    let positions: Vec<u32> = imports.iter().map(|i| i.position).collect();
    let modules = session.modules_at(project, path, &positions)?;
    // The checker names an augmentation it cannot add to a module by its specifier.
    let same = |import: &Import| {
        (imports.iter().zip(&modules)).find_map(|(other, module)| {
            let same = !other.import.augments && other.import.specifier == import.specifier;
            module.clone().filter(|_| same)
        })
    };
    // A file that is not a module has no symbol to name it, so a relative import names it by path.
    Ok((modules.iter().zip(imports))
        .map(|(module, CheckedImport { import, .. })| {
            (module.clone())
                .filter(|module| !import.augments || module.is_absolute())
                .or_else(|| same(import).filter(|_| import.augments))
                .or_else(|| relative(path, import))
        })
        .collect())
}

/// Whether the comments a projection starts with turn its errors on or off: the last line comment
/// that is a directive, as TypeScript reads it. A component's directive is the projection's first
/// line.
fn directive(text: &str) -> Option<bool> {
    let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
    if rest.starts_with("#!") {
        rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
    }
    let mut found = None;
    loop {
        rest = rest.trim_start();
        if let Some(block) = rest.strip_prefix("/*") {
            rest = block.split_once("*/").map_or("", |(_, rest)| rest);
        } else if let Some(comment) = rest.strip_prefix("//") {
            let (line, below) = comment.split_once('\n').unwrap_or((comment, ""));
            let text = line.strip_prefix('/').unwrap_or(line).trim_start();
            let name = text.split(|c: char| c.is_whitespace() || c == ':').next();
            match name.map(str::to_ascii_lowercase).as_deref() {
                Some("@ts-check") => found = Some(true),
                Some("@ts-nocheck") => found = Some(false),
                _ => {}
            }
            rest = below;
        } else {
            return found;
        }
    }
}

/// The JavaScript documents of packages among `external` that TypeScript finds only deeper than
/// `depth`, its `maxNodeModuleJsDepth`, from the `roots` of `project`. An import of one is a level
/// deeper than its importer, and TypeScript reads no import of a file it does not load. A document
/// only files that are no documents import is not counted.
pub(super) fn beyond_depth(
    req: &CheckRequest<'_>,
    (session, project): (&mut Session, &Project),
    paths: &[PathBuf],
    roots: &HashSet<&Path>,
    (external, depth): (&HashSet<PathBuf>, u32),
) -> Result<HashSet<PathBuf>, String> {
    let index: HashMap<&Path, usize> = (paths.iter().enumerate())
        .map(|(file, path)| (path.as_path(), file))
        .collect();
    let mut found: Vec<Option<u32>> = vec![None; paths.len()];
    let mut queue = VecDeque::new();
    for (file, path) in paths.iter().enumerate() {
        if roots.contains(path.as_path()) && !external.contains(path) {
            found[file] = Some(0);
            queue.push_back(file);
        }
    }
    let mut read: HashMap<usize, Vec<usize>> = HashMap::new();
    while let Some(file) = queue.pop_front() {
        let at = found[file].expect("a queued document has a depth");
        if at > depth {
            continue;
        }
        if let Entry::Vacant(slot) = read.entry(file) {
            let imported = (modules(req, session, project, paths, file, None)?.into_iter())
                .flatten()
                .filter_map(|module| index.get(normalized(&module).as_path()).copied())
                .collect();
            slot.insert(imported);
        }
        for &next in &read[&file] {
            let step = u32::from(external.contains(&paths[next]));
            if found[next].is_none_or(|known| at + step < known) {
                found[next] = Some(at + step);
                if step == 0 {
                    queue.push_front(next);
                } else {
                    queue.push_back(next);
                }
            }
        }
    }
    Ok((external.iter())
        .filter(|path| {
            let file = index.get(path.as_path());
            file.and_then(|&file| found[file])
                .is_some_and(|at| at > depth)
        })
        .cloned()
        .collect())
}

/// The file a relative import of `importer` names by its path.
fn relative(importer: &Path, import: &Import) -> Option<PathBuf> {
    if !is_relative(&import.specifier) {
        return None;
    }
    Some(normalized(&importer.parent()?.join(&import.specifier)))
}

fn is_relative(specifier: &str) -> bool {
    specifier.starts_with("./") || specifier.starts_with("../")
}

/// Each import of a checked document that `modules` resolves to one of `untyped_documents`.
pub(super) fn imports<'a>(
    req: &'a CheckRequest<'_>,
    modules: &[(usize, Vec<Option<PathBuf>>)],
    untyped_documents: &UntypedDocuments,
) -> Vec<UntypedImport<'a>> {
    let mut untyped = Vec::new();
    for (file, modules) in modules {
        for (checked, module) in req.imports[*file].iter().zip(modules) {
            let Some(module) = module.as_deref().map(normalized) else {
                continue;
            };
            if untyped_documents.is(&module) {
                untyped.push(UntypedImport {
                    file: *file,
                    import: &checked.import,
                    module,
                    declared: false,
                });
            }
        }
    }
    untyped
}

/// `Unused '@ts-expect-error' directive.`
const UNUSED_DIRECTIVE: u32 = 2578;
/// What a declaration reports of a module that lacks what it names, alone, with a suggestion or
/// with a default to import instead: no such export; no default export.
const NOT_EXPORTED: [u32; 4] = [2305, 2724, 2614, 1192];
/// What `export *` reports of a module that is one value.
const ONE_VALUE: u32 = 2498;
/// `Cannot augment module '{0}' because it resolves to a non-module entity.`
const ONE_VALUE_AUGMENTED: u32 = 2671;
/// `Import declaration conflicts with local declaration of '{0}'.`
const CONFLICT: u32 = 2440;

/// The name an untyped component's module has in a message, where it is read as a type or as a
/// namespace.
const UNTYPED: &str = "__rsvelte_untyped";

/// Whether `found` is one TypeScript does not report of a module that is `any`: a read of it as a
/// type or a namespace, or what a declaration that names one of `untyped` reports.
pub(super) fn hides(
    found: &TypeScriptDiagnostic,
    (untyped, reported): (&[UntypedImport<'_>], bool),
    req: &CheckRequest<'_>,
) -> bool {
    if found.message.contains(&format!("'{UNTYPED}'")) {
        return true;
    }
    let Some(span) = found.span else {
        return false;
    };
    let mut untyped = untyped.iter().filter(|untyped| untyped.file == found.file);
    match found.code {
        // The directive silences an error the checker does not know of.
        UNUSED_DIRECTIVE => untyped.any(|untyped| {
            untyped.import.silenced == Some(span)
                && !untyped.declared
                && !untyped.import.augments
                && reported
        }),
        ONE_VALUE => untyped.any(|untyped| untyped.import.at == span),
        code if code == CONFLICT || NOT_EXPORTED.contains(&code) => {
            // The declaration that names it: the first specifier after the name.
            let declaration = (req.imports[found.file].iter())
                .map(|checked| &checked.import)
                .filter(|import| import.at.start_offset >= span.end_offset)
                .min_by_key(|import| import.at.start_offset);
            declaration
                .is_some_and(|import| untyped.any(|untyped| std::ptr::eq(untyped.import, import)))
        }
        _ => false,
    }
}

/// The paths of the JavaScript documents, checked at `paths` or not: the one answer the run
/// reads whether a document is JavaScript by.
pub(super) fn javascript_documents(
    req: &CheckRequest<'_>,
    root: &Path,
    paths: &[PathBuf],
) -> HashSet<PathBuf> {
    let checked = (paths.iter().enumerate())
        .filter(|&(file, _)| {
            req.mapped(file)
                .is_some_and(|mapped| JAVASCRIPT.contains(&mapped.generated_extension))
        })
        .map(|(_, path)| path.clone());
    let unchecked = (req.stand_ins(root))
        .filter(|(_, stand_in)| stand_in.javascript)
        .map(|(path, _)| path);
    checked.chain(unchecked).collect()
}

/// The files among `reached`, beside the `javascript` documents, that a language reads as
/// JavaScript by their text: components of a package, which are no documents. An import of one
/// that reads the declaration beside it is typed.
pub(super) fn packaged(
    req: &CheckRequest<'_>,
    reached: &HashSet<PathBuf>,
    javascript: &HashSet<PathBuf>,
) -> Vec<PathBuf> {
    let reads = |path: &Path| {
        req.env.reader(path).is_some_and(|reader| {
            std::fs::read_to_string(path).is_ok_and(|text| (reader.is_javascript)(&text))
        })
    };
    (reached.iter())
        .filter(|path| {
            !javascript.contains(*path) && !req.env.reads_declaration(path) && reads(path)
        })
        .cloned()
        .collect()
}

/// The probes, the JavaScript files they import and the tsconfig of their own project, which
/// extends the project's `base`, in its directory `root`: one imports a file by its path, the
/// other a package's.
pub(super) fn probe(root: &Path, overlay: &Path, base: &Path) -> [(PathBuf, String); 6] {
    let probe = overlay.join(PROBE.0);
    let package_probe = overlay.join(PACKAGE_PROBE.0);
    let package = overlay.join("node_modules").join(PACKAGE_PROBE.1);
    let mut config = StructuredDataWriter::new(true);
    config
        .begin_object()
        .key("extends")
        .write_string(&paths::typescript(base))
        .key("compilerOptions")
        .begin_object()
        .key("noEmit")
        .write_boolean(true)
        .end_object();
    write_no_mappers(&mut config);
    config
        .key("include")
        .begin_array()
        .end_array()
        .key("files")
        .begin_array()
        .write_string(&paths::typescript(&probe))
        .write_string(&paths::typescript(&package_probe))
        .end_array()
        .end_object();
    [
        (
            probe,
            format!(
                "import untyped from './{}';\nexport const read: string = untyped;\n",
                PROBE.1
            ),
        ),
        (overlay.join(PROBE.1), "export default 1;\n".to_owned()),
        (
            package_probe,
            format!(
                "import untyped from '{}';\nexport const read: string = untyped;\n\
                 export function implicit(_any) {{}}\n",
                PACKAGE_PROBE.1
            ),
        ),
        (
            package.join("package.json"),
            format!(r#"{{"name":"{}","main":"index.js"}}"#, PACKAGE_PROBE.1),
        ),
        (package.join("index.js"), "export default 1;\n".to_owned()),
        (root.join(PROBE_CONFIG), config.finish()),
    ]
}

/// Which imports of JavaScript TypeScript reads as untyped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum UntypedJavaScript {
    /// None: `allowJs` loads JavaScript, to `maxNodeModuleJsDepth` in packages.
    #[default]
    None,
    /// Those of JavaScript a search of `node_modules` finds, beyond `maxNodeModuleJsDepth`.
    Packages,
    /// Those of JavaScript the tsconfig does not select, which TypeScript does not load.
    Unselected,
    /// All, the selected too: `noImplicitAny` reports an import of any JavaScript.
    All,
}

/// The JavaScript documents whose imports are untyped, by path: all of them, or the `external`
/// ones, which TypeScript does not load.
pub(super) struct UntypedDocuments {
    pub(super) kind: UntypedJavaScript,
    /// At their own paths, and at those the checker reads their sources at.
    pub(super) javascript: HashSet<PathBuf>,
    pub(super) external: HashSet<PathBuf>,
}

impl UntypedDocuments {
    /// Whether an import may be untyped.
    pub(super) fn any(&self) -> bool {
        self.kind == UntypedJavaScript::All && !self.javascript.is_empty()
            || !self.external.is_empty()
    }

    /// Whether an import of `path` is untyped.
    fn is(&self, path: &Path) -> bool {
        self.external.contains(path)
            || self.kind == UntypedJavaScript::All && self.javascript.contains(path)
    }
}

/// Which imports the probes' project reads as untyped, and whether it reports an implicit `any`.
///
/// Without `noImplicitAny` TypeScript reads the JavaScript it does not load as `any` without a
/// TS7016. So each probe assigns its import, a number where it is loaded, to a string.
pub(super) fn reported(
    session: &mut Session,
    project: &Project,
    overlay: &Path,
) -> Result<(UntypedJavaScript, bool), String> {
    let probes = [overlay.join(PROBE.0), overlay.join(PACKAGE_PROBE.0)];
    let files: Vec<&Path> = probes.iter().map(PathBuf::as_path).collect();
    let found = session.diagnostics(project, DiagnosticKind::Semantic, Some(&files))?;
    let [file, package] = probes.map(|probe| -> Vec<u32> {
        (found.iter())
            .filter(|d| d.is_error() && d.file_name.as_deref() == Some(probe.as_path()))
            .map(|d| d.code)
            .collect()
    });
    let untyped = if file.contains(&CODE) {
        UntypedJavaScript::All
    } else if file.is_empty() {
        UntypedJavaScript::Unselected
    } else if package.iter().all(|&code| code == IMPLICIT_ANY) || package.contains(&CODE) {
        UntypedJavaScript::Packages
    } else {
        UntypedJavaScript::None
    };
    Ok((untyped, package.contains(&IMPLICIT_ANY)))
}

mod ambient;
mod loaded;
pub(super) mod reread;
pub(super) use loaded::{Resolver, drop_imported, matched};
