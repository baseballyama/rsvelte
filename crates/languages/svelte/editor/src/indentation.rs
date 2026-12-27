//! The indentation of a component's scripts, which lines an edit adds to a script keep, as the
//! official Svelte language server indents the imports TypeScript adds.

use oxc_span::GetSpan;
use rsvelte_svelte_syntax::syntax_tree::Component;

/// The indentation of the script of `component` whose content holds `offset`.
///
/// It is what is before the script's first statement on that line. `None` for an offset in no
/// script, and for a script whose first statement has no indentation or shares its line.
#[must_use]
pub fn of_script<'t>(component: &Component, text: &'t str, offset: u32) -> Option<&'t str> {
    let script = (component.scripts()).find(|script| {
        script.content.start_offset <= offset && offset <= script.content.end_offset
    })?;
    let program = component.javascript.get_program(script.program);
    let start = program.body.first()?.span().start as usize;
    let before = text.get(..start)?;
    let indentation = &before[before.rfind('\n').map_or(0, |end| end + 1)..];
    let blank = indentation.chars().all(|c| c == ' ' || c == '\t');
    (blank && !indentation.is_empty()).then_some(indentation)
}

/// What the first indented line of `text` starts with, or a tab where none is indented.
#[must_use]
pub fn of_lines(text: &str) -> &str {
    (text.lines())
        .filter(|line| !line.trim().is_empty())
        .map(|line| &line[..line.len() - line.trim_start_matches([' ', '\t']).len()])
        .find(|indentation| !indentation.is_empty())
        .unwrap_or("\t")
}

/// `inserted` with `indentation` before each line it starts that has none; its first line starts
/// one where it is inserted at the start of a line.
#[must_use]
pub fn indented(inserted: &str, at_line_start: bool, indentation: &str) -> String {
    let mut lines = inserted.split('\n');
    let mut indented = String::with_capacity(inserted.len());
    let mut starts = at_line_start;
    while let Some(line) = lines.next() {
        if starts && !line.is_empty() && !line.starts_with([' ', '\t', '\r']) {
            indented.push_str(indentation);
        }
        indented.push_str(line);
        starts = true;
        if lines.clone().next().is_some() {
            indented.push('\n');
        }
    }
    indented
}

#[cfg(test)]
mod tests;
