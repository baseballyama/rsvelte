//! The untyped imports that read an ambient module instead. Where an import reaches no file that
//! TypeScript loads, it reads the module whose pattern, such as `declare module '*.svelte'`,
//! matches the specifier best, and reports TS7016 only without one. The checker loads every
//! content-mapped document, so a probe imports each specifier again in the project without its
//! content mappers, from a directory where no relative specifier reaches a file.

use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_typescript_api::{DiagnosticKind, Layer, Session};

use super::{NOT_EXPORTED, UntypedImport};

const DIRECTORY: &str = "ambient";
const PROBE: &str = "ambient-probe.ts";
const CONFIG: &str = "ambient-probe.json";

/// No file has this character in its name, so a specifier with it reaches none.
const NOWHERE: &str = "\u{1}";

/// `Module '{0}' has no default export.`
const NO_DEFAULT: u32 = 1192;

/// What the ambient modules declare of the untyped imports, by the component each reads: the text
/// that reads as its module, or `None` where its imports do not agree on one such text.
pub(super) type Declared = HashMap<PathBuf, Option<String>>;

/// Marks each of `untyped` whose specifier an ambient module's pattern matches as declared. The
/// probe's project has the overlay's `roots` but those of a content-mapped `extension`; `config`
/// gives the text of its tsconfig, without the content mappers, from its roots.
///
/// # Errors
/// The checker fails.
pub(super) fn declared(
    session: &mut Session,
    layer: &mut Layer,
    overlay: &Path,
    (roots, extensions): (&[PathBuf], &BTreeSet<&str>),
    config: &dyn Fn(&[PathBuf]) -> String,
    untyped: &mut [UntypedImport<'_>],
) -> Result<Declared, String> {
    let mut declared = Declared::new();
    if untyped.is_empty() {
        return Ok(declared);
    }
    // Below as many directories as a specifier goes up, its `..` stays where no file is.
    let up = (untyped.iter())
        .map(|untyped| parents(&untyped.import.specifier))
        .fold(0, usize::max);
    let mut probe = overlay.join(DIRECTORY);
    for _ in 0..=up {
        probe.push("_");
    }
    probe.push(PROBE);
    let (text, positions) = probe_text(untyped);
    let unmapped = (roots.iter()).filter(|root| {
        let name = root.as_os_str().to_string_lossy();
        !extensions.iter().any(|extension| name.ends_with(extension))
    });
    let roots: Vec<PathBuf> = std::iter::once(probe.clone())
        .chain(unmapped.cloned())
        .collect();
    let config_path = overlay.join(CONFIG);
    layer.files.insert(config_path.clone(), config(&roots));
    layer.files.insert(probe.clone(), text);
    let project = (session.open(&[&config_path], layer)?.into_iter().next())
        .ok_or("the checker opened no ambient probe")?;
    let modules = session.modules_at(&project, &probe, &positions)?;
    // A file's module is named by its absolute path, an ambient module by its name. One that is
    // augmented by the specifier has the specifier as its name.
    let ambient = |line: usize| modules[line].as_ref().filter(|module| module.is_relative());
    let pattern =
        |line: &usize| ambient(*line).is_some_and(|it| it.to_string_lossy().contains('*'));
    let matched: Vec<Option<usize>> = (0..untyped.len())
        .map(|index| {
            let line = index * 2;
            ambient(line)?;
            Some([line, line + 1].into_iter().find(pattern).unwrap_or(line))
        })
        .collect();
    let found = if matched.iter().any(Option::is_some) {
        session.diagnostics(&project, DiagnosticKind::Semantic, Some(&[&probe]))?
    } else {
        Vec::new()
    };
    session.release(project.snapshot)?;
    let lacks = |line: usize, codes: &[u32]| {
        (found.iter()).any(|found| {
            codes.contains(&found.code)
                && (found.start_position).is_some_and(|start| start.line as usize == line)
        })
    };
    for (untyped, matched) in untyped.iter_mut().zip(&matched) {
        untyped.declared = matched.is_some();
        // `declare module '*.svelte';` lacks no name: each is `any`.
        let face = (matched.filter(|&line| lacks(line, &NOT_EXPORTED))).and_then(|line| {
            face(
                &ambient(line)?.to_string_lossy(),
                !lacks(line, &[NO_DEFAULT]),
            )
        });
        (declared.entry(untyped.module.clone()))
            .and_modify(|known| {
                if *known != face {
                    *known = None;
                }
            })
            .or_insert(face);
    }
    Ok(declared)
}

/// The text of a module with what the ambient module of `pattern` exports, which a specifier that
/// matches it and reaches no file names.
fn face(pattern: &str, default: bool) -> Option<String> {
    let (start, end) = pattern.split_once('*')?;
    let mut specifier = StructuredDataWriter::new(false);
    specifier.write_string(&format!("{start}{NOWHERE}{end}"));
    let specifier = specifier.finish();
    let default = if default {
        format!("export {{ default }} from {specifier};\n")
    } else {
        String::new()
    };
    Some(format!("export * from {specifier};\n{default}"))
}

/// How many directories `specifier` goes up.
fn parents(specifier: &str) -> usize {
    (Path::new(specifier).components())
        .filter(|c| *c == Component::ParentDir)
        .count()
}

/// `specifier` where no module augments it, with the same extension.
fn unaugmented(specifier: &str) -> String {
    let name = specifier.rfind('/').map_or(0, |slash| slash + 1);
    let at = specifier[name..]
        .find('.')
        .map_or(specifier.len(), |dot| name + dot);
    format!("{}{NOWHERE}{}", &specifier[..at], &specifier[at..])
}

/// The probe, with two lines for each of `untyped`, an import of its specifier and one of that
/// `unaugmented`, and where the checker reads each specifier, in UTF-16 code units.
fn probe_text(untyped: &[UntypedImport<'_>]) -> (String, Vec<u32>) {
    let mut text = String::new();
    let mut positions = Vec::with_capacity(untyped.len() * 2);
    let mut units = 0;
    let specifiers = untyped.iter().flat_map(|untyped| {
        let specifier = &untyped.import.specifier;
        [specifier.clone(), unaugmented(specifier)]
    });
    for specifier in specifiers {
        let mut literal = StructuredDataWriter::new(false);
        literal.write_string(&specifier);
        let start = "import _, { __rsvelte_probe } from ";
        let line = format!("{start}{};\n", literal.finish());
        // Inside the string literal.
        positions.push(units + start.len() as u32 + 1);
        units += line.encode_utf16().count() as u32;
        text.push_str(&line);
    }
    (text, positions)
}
