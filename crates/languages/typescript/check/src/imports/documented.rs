//! The modules the `JSDoc` of a JavaScript file names, in a type or in an `@import` tag.

use oxc_allocator::Allocator;
use oxc_ast::Comment;
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_span::SourceType;
use rsvelte_kernel::source::positions::Span;

use super::Specifiers;
use crate::Import;

/// The tags that start with a type in braces.
const TYPED: &[&str] = &[
    "arg",
    "argument",
    "augments",
    "enum",
    "extends",
    "implements",
    "param",
    "prop",
    "property",
    "return",
    "returns",
    "satisfies",
    "template",
    "this",
    "type",
    "typedef",
];

/// Each module specifier the `JSDoc` among `comments` names, in order.
pub(super) fn imports(comments: &[Comment], source: &str) -> Vec<Import> {
    let mut found = Vec::new();
    for comment in comments {
        let text = &source[comment.span.start as usize..comment.span.end as usize];
        let Some(body) = (text.strip_prefix("/**")).and_then(|text| text.strip_suffix("*/")) else {
            continue;
        };
        if body.contains("import") {
            in_body(&without_margin(body), comment.span.start + 3, &mut found);
        }
    }
    found
}

/// `body` with a space for each `*` that starts a line.
fn without_margin(body: &str) -> String {
    let mut text = String::with_capacity(body.len());
    for line in body.split_inclusive('\n') {
        let rest = line.trim_start();
        if let Some(after) = rest.strip_prefix('*') {
            text.push_str(&line[..line.len() - rest.len()]);
            text.push(' ');
            text.push_str(after);
        } else {
            text.push_str(line);
        }
    }
    text
}

/// Reads the tags of `body`, which starts at `offset` of the file.
fn in_body(body: &str, offset: u32, found: &mut Vec<Import>) {
    let mut tags: Vec<usize> = Vec::new();
    let mut start = 0;
    for line in body.split_inclusive('\n') {
        let rest = line.trim_start();
        if rest.starts_with('@') {
            tags.push(start + line.len() - rest.len());
        }
        start += line.len();
    }
    for (index, &tag) in tags.iter().enumerate() {
        let end = tags.get(index + 1).copied().unwrap_or(body.len());
        let text = &body[tag + 1..end];
        let name = text.find(|c: char| !c.is_ascii_alphabetic());
        let (name, rest) = text.split_at(name.unwrap_or(text.len()));
        let at = offset + (end - rest.len()) as u32;
        if name == "import" {
            // The tag may have a comment after its specifier.
            let quotes = rest.match_indices(['"', '\'']).skip(1);
            let known = found.len();
            for (quote, _) in quotes {
                parsed("import", &rest[..=quote], at, found);
                if found.len() > known {
                    break;
                }
            }
        } else if TYPED.contains(&name) {
            let braced = rest.trim_start();
            if let Some(length) = closing(braced) {
                // What JSDoc adds to a type: `?T`, `!T`, `...T` and `T=`.
                let marked = braced[1..length].trim_end_matches('=');
                let plain = marked.trim_start_matches([' ', '?', '!', '.']);
                let before = rest.len() - braced.len() + 1 + marked.len() - plain.len();
                parsed("type _ =", plain, at + before as u32, found);
            }
        }
    }
}

/// Where the brace that `text` starts with closes.
fn closing(text: &str) -> Option<usize> {
    if !text.starts_with('{') {
        return None;
    }
    let mut depth = 0_u32;
    let mut string = None;
    text.bytes().position(|byte| {
        match byte {
            _ if string.is_some() => {
                if string == Some(byte) {
                    string = None;
                }
                return false;
            }
            b'"' | b'\'' => string = Some(byte),
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        depth == 0
    })
}

/// Reads `text`, which starts at `at` of the file, as the rest of a statement that starts with
/// `keyword`.
fn parsed(keyword: &str, text: &str, at: u32, found: &mut Vec<Import>) {
    if !text.contains(['"', '\'']) {
        return;
    }
    let statement = format!("{keyword}{text}");
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, &statement, SourceType::ts())
        .parse()
        .program;
    let mut specifiers = Specifiers {
        found: Vec::new(),
        module: false,
        javascript: false,
    };
    specifiers.visit_program(&program);
    let moved = |offset: u32| offset - keyword.len() as u32 + at;
    found.extend(specifiers.found.into_iter().map(|import| Import {
        at: Span::new(moved(import.at.start_offset), moved(import.at.end_offset)),
        ..import
    }));
}

#[cfg(test)]
mod tests;
