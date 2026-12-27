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
}

impl UntypedImport<'_> {
    /// Whether a comment of the document silences what TypeScript reports for the import.
    pub(super) fn silenced(&self, req: &CheckRequest<'_>) -> bool {
        self.import.silenced.is_some() || directive(req.files[self.file]) == Some(false)
    }

    /// What TypeScript reports for the import: an augmentation is an error whether or not an
    /// `implicit_any` is one.
    pub(super) fn finding(&self, implicit_any: bool) -> Option<TypeScriptDiagnostic> {
        let specifier = &self.import.specifier;
        let module = paths::typescript(&self.module);
        let (code, message) = if self.import.augments {
            let message = format!(
                "Invalid module name in augmentation. Module '{specifier}' resolves to an untyped \
                 module at '{module}', which cannot be augmented."
            );
            (AUGMENTATION, message)
        } else if implicit_any {
            let message = format!(
                "Could not find a declaration file for module '{specifier}'. '{module}' implicitly \
                 has an 'any' type."
            );
            (CODE, message)
        } else {
            return None;
        };
        Some(TypeScriptDiagnostic {
            file: self.file,
            code,
            message,
            span: Some(self.import.at),
            synthesized: None,
            syntactic: false,
        })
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
    javascript: &HashSet<PathBuf>,
) -> Result<Vec<Option<PathBuf>>, String> {
    let imports = &req.imports[file];
    if imports.is_empty()
        || javascript.contains(&paths[file])
            && !directive(req.files[file]).unwrap_or(project.check_javascript)
    {
        return Ok(Vec::new());
    }
    let positions: Vec<u32> = imports.iter().map(|i| i.position).collect();
    let modules = session.modules_at(project, &paths[file], &positions)?;
    // A file that is not a module has no symbol to name it, so a relative import names it by path.
    Ok((modules.into_iter().zip(imports))
        .map(|(module, checked)| module.or_else(|| relative(&paths[file], &checked.import)))
        .collect())
}

/// Whether the comments a projection starts with turn its errors on or off. A component's directive
/// is the projection's first line.
fn directive(text: &str) -> Option<bool> {
    (text.lines().map(str::trim))
        .take_while(|line| line.is_empty() || line.starts_with("//"))
        .filter_map(
            |line| match line.trim_start_matches('/').split_whitespace().next() {
                Some("@ts-check") => Some(true),
                Some("@ts-nocheck") => Some(false),
                _ => None,
            },
        )
        .last()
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
            let imported = (modules(req, session, project, paths, file, &HashSet::new())?
                .into_iter())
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
    let specifier = &import.specifier;
    let relative = specifier.starts_with("./") || specifier.starts_with("../");
    relative.then_some(normalized(&importer.parent()?.join(specifier)))
}

/// Each import of a checked document that `modules` resolves to one of `untyped_documents`.
pub(super) fn imports<'a>(
    req: &'a CheckRequest<'_>,
    modules: &[(usize, Vec<Option<PathBuf>>)],
    untyped_documents: &UntypedDocuments,
) -> Vec<UntypedImport<'a>> {
    let mut untyped = Vec::new();
    for (file, modules) in modules {
        for (CheckedImport { import, .. }, module) in req.imports[*file].iter().zip(modules) {
            let Some(module) = module.as_deref().map(normalized) else {
                continue;
            };
            if untyped_documents.is(&module) {
                untyped.push(UntypedImport {
                    file: *file,
                    import,
                    module,
                });
            }
        }
    }
    untyped
}

/// Drops from `external` each document an import of a typed document reaches other than by a
/// search of `node_modules`: TypeScript loads a JavaScript file such an import reaches, whatever
/// else reaches it, and svelte-check reads only that import's resolution, not its link.
pub(super) fn drop_loaded(
    req: &CheckRequest<'_>,
    paths: &[PathBuf],
    modules: &[(usize, Vec<Option<PathBuf>>)],
    external: &mut HashSet<PathBuf>,
) {
    let mut loaded = Vec::new();
    for (file, modules) in modules {
        for (CheckedImport { import, .. }, module) in req.imports[*file].iter().zip(modules) {
            if let Some(module) = module.as_deref().map(normalized)
                && !searched(&import.specifier, &module)
                && external.remove(&module)
            {
                loaded.push(module);
            }
        }
    }
    drop_imported(req, paths, loaded, external);
}

/// Whether TypeScript reads an import of `specifier` that reaches `module` as a search of
/// `node_modules` (`isExternalLibraryImport`): a relative or rooted one is not, unless its path
/// passes through `node_modules`.
fn searched(specifier: &str, module: &Path) -> bool {
    let rest = (specifier.strip_prefix("..")).or_else(|| specifier.strip_prefix('.'));
    let relative = rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '\\']))
        || Path::new(specifier).has_root();
    !relative || module.components().any(|c| c.as_os_str() == "node_modules")
}

/// `Unused '@ts-expect-error' directive.`
const UNUSED_DIRECTIVE: u32 = 2578;
/// `Value refers to a value, but is being used as a type here.`
const VALUE_AS_TYPE: u32 = 2749;
/// `File '{0}' is not a module.`
const NOT_A_MODULE: u32 = 2306;

/// `Module has no exported member`, alone, with a suggestion, or with a default to import.
/// What an import reports of a module that lacks what it names: no such export, alone, with a
/// suggestion or with a default to import instead; no default export.
const NOT_EXPORTED: [u32; 4] = [2305, 2724, 2614, 1192];

/// Whether `found` is one TypeScript does not report on an import that is `any`: a read of a name
/// one of `untyped` binds, as a type, or what its declaration says the module lacks or is not. The
/// projection's export of a JavaScript component is a value only, and a stand-in may export less
/// than the component or be no module.
pub(super) fn hides(
    found: &TypeScriptDiagnostic,
    (untyped, reported): (&[UntypedImport<'_>], bool),
    req: &CheckRequest<'_>,
) -> bool {
    let Some(span) = found.span else {
        return false;
    };
    let read = span.text(req.text(found.file));
    let mut untyped = untyped.iter().filter(|untyped| untyped.file == found.file);
    match found.code {
        VALUE_AS_TYPE => {
            untyped.any(|untyped| untyped.import.names.iter().any(|name| name == read))
        }
        // The directive silences an error the checker does not know of.
        UNUSED_DIRECTIVE => untyped.any(|untyped| {
            (reported || untyped.import.augments) && untyped.import.silenced == Some(span)
        }),
        NOT_A_MODULE => untyped.any(|untyped| untyped.import.at == span),
        code if NOT_EXPORTED.contains(&code) => {
            // The declaration that names it: the first specifier after the name.
            let declaration = (req.imports[found.file].iter())
                .map(|checked| &checked.import)
                .filter(|import| import.at.start_offset >= span.end_offset)
                .min_by_key(|import| import.at.start_offset);
            declaration.is_some_and(|import| {
                let mut names = import.imported.iter().chain(&import.names);
                names.any(|name| name == read)
                    && untyped.any(|untyped| std::ptr::eq(untyped.import, import))
            })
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
        let name = path.to_string_lossy();
        let mut languages = req.env.javascript.iter();
        languages.any(|&(extension, reads)| {
            name.ends_with(extension) && std::fs::read_to_string(path).is_ok_and(|t| reads(&t))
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
    pub(super) all: bool,
    pub(super) javascript: HashSet<PathBuf>,
    pub(super) external: HashSet<PathBuf>,
}

impl UntypedDocuments {
    /// Whether an import of `path` is untyped.
    fn is(&self, path: &Path) -> bool {
        self.external.contains(path) || self.all && self.javascript.contains(path)
    }

    /// Whether TypeScript would not load `path`: it loads no untyped JavaScript file the tsconfig
    /// does not select, whatever imports it, as the project `reached` only through an import, nor
    /// a component a search of `node_modules` finds beyond `maxNodeModuleJsDepth`.
    pub(super) fn unloaded(&self, path: &Path, reached: &HashSet<PathBuf>) -> bool {
        self.is(path) && (reached.contains(path) || self.external.contains(path))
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

/// Tells a projection that an import of a JavaScript document is untyped, as TypeScript reads a
/// JavaScript file it does not include: `__rsvelte_check_options` gains `untypedJavaScript`.
pub(super) fn options_declaration(overlay: &Path) -> (PathBuf, String) {
    (
        overlay.join("check-options.d.ts"),
        "interface __rsvelte_check_options {\n\tuntypedJavaScript: true;\n}\n".to_owned(),
    )
}

pub(super) mod ambient;
mod loaded;
pub(super) use loaded::drop_imported;

#[cfg(test)]
mod tests;
