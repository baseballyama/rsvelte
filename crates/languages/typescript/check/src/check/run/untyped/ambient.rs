//! The untyped imports that read an ambient module instead. Where an import reaches no file that
//! TypeScript loads, it reads the module whose pattern, such as `declare module '*.svelte'`,
//! matches the specifier best, and reports TS7016 only without one. The checker loads every
//! content-mapped document, so a probe imports each specifier again in the project without its
//! content mappers, from a directory where no relative specifier reaches a file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_typescript_api::{Layer, Session};

use super::UntypedImport;
use crate::check::{CheckRequest, Import};

const DIRECTORY: &str = "ambient";
const PROBE: &str = "ambient-probe.ts";
const CONFIG: &str = "ambient-probe.json";

/// No file has this character in its name, so a specifier with it reaches none.
const NOWHERE: &str = "\u{1}";

/// An import that reads an ambient module.
pub(super) struct AmbientImport<'a> {
    import: UntypedImport<'a>,
    /// The module's pattern, such as `*.svelte`.
    pattern: String,
}

/// Takes from `untyped` each whose specifier an ambient module's pattern matches. The probe's
/// project has the overlay's `roots` but those of a content-mapped `extension`; `config` gives the
/// text of its tsconfig, without the content mappers, from its roots.
///
/// # Errors
/// The checker fails.
pub(super) fn take_matched<'a>(
    session: &mut Session,
    layer: &mut Layer,
    overlay: &Path,
    (roots, extensions): (&[PathBuf], &BTreeSet<&str>),
    config: &dyn Fn(&[PathBuf]) -> String,
    untyped: &mut Vec<UntypedImport<'a>>,
) -> Result<Vec<AmbientImport<'a>>, String> {
    if untyped.is_empty() {
        return Ok(Vec::new());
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
    session.release(project.snapshot)?;
    let mut matched = Vec::new();
    for (import, module) in std::mem::take(untyped).into_iter().zip(modules) {
        // A file's module is named by its absolute path, an ambient module by its name.
        match module.filter(|module| module.is_relative()) {
            Some(module) => matched.push(AmbientImport {
                import,
                pattern: module.to_string_lossy().into_owned(),
            }),
            None => untyped.push(import),
        }
    }
    Ok(matched)
}

/// The texts the checker reads of a document in place of its own.
pub(in crate::check::run) struct Texts {
    pub(in crate::check::run) projection: String,
    /// The source of a content-mapped document, which its projection must match.
    pub(in crate::check::run) source: Option<String>,
}

/// The texts, by document, in which each of `matched` reaches no file, so that the checker reads
/// its ambient module. No other position in them moves.
pub(super) fn texts(
    req: &CheckRequest<'_>,
    matched: &[AmbientImport<'_>],
) -> BTreeMap<usize, Texts> {
    let mut texts = BTreeMap::new();
    for AmbientImport { import, pattern } in matched {
        let file = import.file;
        let Import { specifier, at, .. } = import.import;
        let texts = texts.entry(file).or_insert_with(|| Texts {
            projection: req.files[file].to_owned(),
            source: req.mapped(file).map(|mapped| mapped.source.clone()),
        });
        // A specifier with an escape is not in the text as it reads.
        let holds = |text: &str, start: u32| {
            (text.get(start as usize..)).is_some_and(|rest| rest.starts_with(specifier.as_str()))
        };
        let own = at.start_offset + 1;
        if !holds(&texts.projection, import.generated)
            || (texts.source.as_ref()).is_some_and(|source| !holds(source, own))
        {
            continue;
        }
        let Some(replaced) = replaced(specifier, pattern) else {
            continue;
        };
        let replace = |text: &mut String, start: u32| {
            let at = start as usize + replaced;
            text.replace_range(at..=at, NOWHERE);
        };
        replace(&mut texts.projection, import.generated);
        if let Some(source) = &mut texts.source {
            replace(source, own);
        }
    }
    texts
}

/// The last byte of `specifier` that the star of `pattern` stands for and that is a character.
fn replaced(specifier: &str, pattern: &str) -> Option<usize> {
    let (prefix, suffix) = pattern.split_once('*')?;
    let end = specifier.len().checked_sub(suffix.len())?;
    let star = specifier.get(prefix.len()..end)?;
    Some(prefix.len() + star.rfind(|c: char| c.is_ascii())?)
}

/// How many directories `specifier` goes up.
fn parents(specifier: &str) -> usize {
    (Path::new(specifier).components())
        .filter(|c| *c == Component::ParentDir)
        .count()
}

/// The probe, one import of each specifier of `untyped`, and where the checker reads each
/// specifier, in UTF-16 code units.
fn probe_text(untyped: &[UntypedImport<'_>]) -> (String, Vec<u32>) {
    let mut text = String::new();
    let mut positions = Vec::with_capacity(untyped.len());
    let mut units = 0;
    for untyped in untyped {
        let mut literal = StructuredDataWriter::new(false);
        literal.write_string(&untyped.import.specifier);
        let line = format!("import {};\n", literal.finish());
        // Inside the string literal, after `import "`.
        positions.push(units + 8);
        units += line.encode_utf16().count() as u32;
        text.push_str(&line);
    }
    (text, positions)
}

#[cfg(test)]
mod tests;
