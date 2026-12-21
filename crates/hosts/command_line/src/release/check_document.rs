//! The type check of one document in its project, as `rsvelte typecheck` checks the project.

use std::path::Path;

use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::paths::canonicalize;

use crate::commands::typecheck::{self, Checked};
use crate::configuration;

/// What `rsvelte typecheck` reports in the file `file_name` when it has `text`, as a JSON array.
///
/// It checks the project in `directory`; `file_name` is relative to it or absolute. Each finding
/// has its severity, code, message, and start and end as zero-based lines and characters.
///
/// # Errors
///
/// The file or the configuration cannot be read, the project does not select the file, or the
/// check cannot take it.
pub fn check_document(directory: &Path, file_name: &str, text: &str) -> Result<String, String> {
    let given = directory.join(file_name);
    let path = canonicalize(&given).map_err(|e| format!("{}: {e}", given.display()))?;
    let (reg, _) = crate::configured_registry(
        &configuration::Options::default(),
        &[],
        super::installation(super::TYPECHECK),
        directory,
    )?;
    let is_document = |other: &Path| canonicalize(other).is_ok_and(|real| real == path);
    let open = |other: &Path| is_document(other).then(|| text.to_owned());
    let files = match typecheck::check(&reg, super::TYPECHECK, &open)? {
        Checked::Files(files) => files,
        Checked::Problems(problems) => {
            let problems = (problems.iter())
                .map(|(path, problem)| format!("{}: {}", path.display(), problem.message));
            return Err(problems.collect::<Vec<_>>().join("\n"));
        }
    };
    let (_, result) = (files.into_iter())
        .find(|(document, _)| is_document(document.file_path()))
        .ok_or_else(|| format!("{file_name}: the project does not select it"))?;
    if let Some(panic) = result.panic {
        return Err(format!("{file_name}: rsvelte panicked: {panic}"));
    }
    let outputs = || result.outputs.iter().map(|(_, output)| output);
    // A finding is about the document; a diagnostic says why it could not be checked.
    if let Some(failure) = outputs().flat_map(|output| &output.diagnostics).next() {
        return Err(format!("{file_name}: {}", failure.message));
    }
    let findings = outputs().flat_map(|output| &output.findings);
    Ok(render(
        &path,
        text,
        findings.map(|finding| &finding.diagnostic),
    ))
}

/// The findings of a document with `text` at `path`, placed as `rsvelte typecheck` places them.
fn render<'d>(path: &Path, text: &str, found: impl Iterator<Item = &'d Diagnostic>) -> String {
    let place = typecheck::placement(path, text);
    let mut w = StructuredDataWriter::new(true);
    w.begin_array();
    for d in found {
        w.begin_object()
            .key("severity")
            .write_string(d.severity.as_str())
            .key("code")
            .write_string(&d.code)
            .key("message")
            .write_string(&d.message);
        for (key, at) in [("start", d.span.start_offset), ("end", d.span.end_offset)] {
            let at = place(at);
            w.key(key)
                .begin_object()
                .key("line")
                .write_number(at.line - 1)
                .key("character")
                .write_number(at.column)
                .end_object();
        }
        w.end_object();
    }
    w.end_array();
    w.finish()
}
