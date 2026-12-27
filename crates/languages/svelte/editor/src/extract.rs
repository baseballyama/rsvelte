//! A component made of a selection of another's markup, as the official Svelte language server's
//! "Extract Component" makes it.
//!
//! The new component takes the selected markup and a copy of each script and the style sheet,
//! with their relative module names written for its folder. The selection becomes an element of
//! the new component, which the first script imports.

use std::path::{Component as PathComponent, Path, PathBuf};

use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_syntax::syntax_tree::RuleKind;
use rsvelte_svelte_syntax::syntax_tree::Component;

use crate::imports;

/// The edits of an extraction.
#[derive(Debug, PartialEq, Eq)]
pub struct Extraction {
    /// The new component's path, relative to the old one's folder, starting with `.`.
    pub path: String,
    /// The new component's file.
    pub file: PathBuf,
    /// The element that replaces the selection.
    pub element: String,
    /// Where the import goes, and its text.
    pub import: (u32, String),
    /// The text of the new component.
    pub text: String,
}

/// The extraction of `selection` from `text`, which `component` reads, into the component at
/// `path`. `start_tag` starts the script the import gets where `text` has none.
///
/// `path` is a name or a path relative to `folder`, the old component's. There is none where the
/// selection does not start and end at a word's edge or lies in a script or the style sheet.
#[must_use]
pub fn extract(
    component: &Component,
    text: &str,
    folder: &Path,
    selection: Span,
    path: &str,
    start_tag: &str,
) -> Option<Extraction> {
    if !selectable(component, text, selection) {
        return None;
    }
    let (path, name) = named(path);
    let import = format!("\n  import {name} from '{path}';\n");
    let import = match component.instance.as_ref().or(component.module.as_ref()) {
        Some(script) => (script.content.start_offset, import),
        None => (0, format!("{start_tag}\n{import}</script>")),
    };
    let parent = Path::new(&path).parent().unwrap_or_else(|| Path::new(""));
    let up = imports::relative_path(&normalized(&folder.join(parent)), folder).unwrap_or_default();
    let moved = |written: &str| moved(&up, written);
    let selected = selection.text(text);
    let mut parts = vec![(selection.start_offset, format!("{selected}\n\n"))];
    let specifiers = imports::relative(component, text);
    for script in [component.instance.as_ref(), component.module.as_ref()]
        .into_iter()
        .flatten()
    {
        let names = (specifiers.iter())
            .filter(|name| inside(script.span, name.span))
            .map(|name| (name.span, moved(name.text)));
        let copy = rewritten(text, script.span, names);
        parts.push((script.span.start_offset, format!("{copy}\n\n")));
    }
    if let Some(style) = &component.style {
        let names = style_imports(component, text).map(|(span, value)| (span, moved(value)));
        let copy = rewritten(text, style.span, names);
        parts.push((style.span.start_offset, format!("{copy}\n\n")));
    }
    parts.sort_by_key(|(start, _)| *start);
    Some(Extraction {
        element: format!("<{name}></{name}>"),
        file: normalized(&folder.join(&path)),
        path,
        import,
        text: parts.into_iter().map(|(_, part)| part).collect(),
    })
}

const fn inside(outer: Span, inner: Span) -> bool {
    outer.start_offset <= inner.start_offset && inner.end_offset <= outer.end_offset
}

/// Whether `selection` starts and ends at a word's edge or the text's, and lies outside the
/// scripts and the style sheet.
fn selectable(component: &Component, text: &str, selection: Span) -> bool {
    let (start, end) = (
        selection.start_offset as usize,
        selection.end_offset as usize,
    );
    let edge = |c: Option<char>| {
        c.is_some_and(|c| c.is_whitespace() || !(c.is_alphanumeric() || c == '_'))
    };
    let valid_start = start == 0 || edge(text[..start].chars().next_back());
    let valid_end = end == text.len() || edge(text[end..].chars().next());
    let in_tag = component
        .scripts()
        .any(|script| inside(script.content, selection))
        || (component.style.as_ref()).is_some_and(|style| inside(style.content, selection));
    valid_start && valid_end && !in_tag
}

/// `path` as a relative path to a `.svelte` file, and the component's name.
fn named(path: &str) -> (String, String) {
    let mut path = if path.is_empty() {
        "./NewComponent.svelte".to_owned()
    } else {
        path.to_owned()
    };
    if !path.ends_with(".svelte") {
        path.push_str(".svelte");
    }
    if !path.starts_with('.') {
        path.insert_str(0, "./");
    }
    let file = path.rsplit('/').next().unwrap_or_default();
    let name = file.split(".svelte").next().unwrap_or_default().to_owned();
    (path, name)
}

/// The relative name in the quotes of each `@import` of the style sheet, with where it is.
fn style_imports<'t>(
    component: &Component,
    text: &'t str,
) -> impl Iterator<Item = (Span, &'t str)> {
    let sheet = crate::stylesheet::of(component, text).ok().flatten();
    (sheet.into_iter().flat_map(|sheet| sheet.rules.iter())).filter_map(move |rule| {
        let RuleKind::At { name, prelude, .. } = rule.kind else {
            return None;
        };
        if !name.text(text).eq_ignore_ascii_case("import") {
            return None;
        }
        let written = prelude.text(text);
        let quote = written
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"' | '`'))?;
        let value = &written[1..=written[1..].find(quote)?];
        let start = prelude.start_offset + 1;
        (value.starts_with("./") || value.starts_with("../"))
            .then(|| (Span::new(start, start + value.len() as u32), value))
    })
}

/// The text of `span` with each name of `names` in it replaced.
fn rewritten(text: &str, span: Span, names: impl Iterator<Item = (Span, String)>) -> String {
    let mut out = String::new();
    let mut at = span.start_offset as usize;
    for (name, new) in names {
        out.push_str(&text[at..name.start_offset as usize]);
        out.push_str(&new);
        at = name.end_offset as usize;
    }
    out.push_str(&text[at..span.end_offset as usize]);
    out
}

/// The relative module name `written`, for a folder `up` from the old one, as `path.join` writes
/// it.
fn moved(up: &str, written: &str) -> String {
    let joined = normalized(&Path::new(up).join(written));
    let joined = joined.to_string_lossy().replace('\\', "/");
    if joined.starts_with('.') {
        joined
    } else {
        format!("./{joined}")
    }
}

/// `path` with its `.` and `..` resolved by the names before them, as `path.normalize` does.
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            PathComponent::CurDir => {}
            PathComponent::ParentDir
                if matches!(out.components().next_back(), Some(PathComponent::Normal(_))) =>
            {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests;
