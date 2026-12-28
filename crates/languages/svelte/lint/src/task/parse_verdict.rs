//! What svelte-eslint-parser throws on a document, which decides whether the rules run.

use std::borrow::Cow;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::characters::{is_ecmascript_line_terminator, is_ecmascript_whitespace};
use rsvelte_svelte_syntax::syntax_tree::Component;
use rsvelte_typescript_tree::SyntaxError;

use crate::computation::{ModuleAsTypeScript, read_as_svelte_eslint_parser};

/// What svelte-eslint-parser does with the document.
pub(super) enum Verdict<'a> {
    /// It throws this message at this offset.
    Throws(Cow<'a, str>, u32),
    /// This port cannot tell what it throws.
    Refused(Diagnostic),
    /// It parses the document, and the rules read it.
    Parses,
}

/// svelte-eslint-parser throws Svelte's parse error, which `ESLint` reports as the one finding: the
/// markup's, or a JavaScript one in the template's expressions, which Svelte's parser reads too. It
/// parses a script itself, with typescript-eslint whatever the script's language, and throws what
/// that rejects; the rules read a script it parses.
pub(super) fn parse_verdict<'a>(context: &'a DocumentContext<'_>) -> Verdict<'a> {
    if !rsvelte_svelte_syntax::matches(context.document) {
        return module_rejection(context).map_or(Verdict::Parses, |(message, at)| {
            Verdict::Throws(message, at)
        });
    }
    let javascript_error =
        rsvelte_svelte_semantic::javascript_error::of_document(context, |_| true);
    let (error, component) = match (
        context.get::<rsvelte_svelte_syntax::Parsed>(),
        &javascript_error,
    ) {
        (Err(error), javascript_error) => (javascript_error.as_ref().unwrap_or(error), None),
        (Ok(component), Some(error)) => (error, Some(component)),
        (Ok(component), None) => return unchecked_verdict(component),
    };
    // svelte-eslint-parser reads a self-closing `<script …/>` or `<style …/>` as an element.
    if !rsvelte_svelte_syntax::parse::in_script_content(
        context.source_text(),
        error.span.start_offset,
    ) && (component.is_some() || read_as_svelte_eslint_parser(context).is_err())
    {
        return Verdict::Throws(Cow::Owned(error.message.clone()), error.span.start_offset);
    }
    match typescript_eslint_verdict(context) {
        TypescriptEslint::Throws(message, at) => Verdict::Throws(message, at),
        // tsc's scanner rejects what oxc and Svelte's parser both read.
        verdict => match component.and_then(grammar::scanner_rejection) {
            Some((message, at)) => Verdict::Throws(Cow::Owned(message), at),
            None if matches!(verdict, TypescriptEslint::Unknown) => Verdict::Refused(error.clone()),
            None => Verdict::Parses,
        },
    }
}

/// What typescript-eslint throws in a component Svelte's parser reads whole: what that lets pass.
fn unchecked_verdict(component: &Component) -> Verdict<'static> {
    tree_rejection(component, component.javascript.unchecked_errors())
        .map_or(Verdict::Parses, |(message, at)| {
            Verdict::Throws(message, at)
        })
}

/// What typescript-eslint rejects in scripts it parses: what tsc reports as it parses and oxc
/// reads, else its own checks of the parsed tree, of `errors` among them.
fn tree_rejection<'e>(
    component: &Component,
    errors: impl IntoIterator<Item = &'e SyntaxError>,
) -> Option<(Cow<'static, str>, u32)> {
    if let Some(rejection) = parse_rejection(component) {
        return Some(rejection);
    }
    let tree = &component.javascript;
    let programs = grammar::module_first_programs(component);
    (rsvelte_typescript_tree::typescript_eslint_check(tree, errors, programs))
        .or_else(|| {
            let message = "Decorators are not valid here.";
            grammar::misplaced_parameter_decorator(component).map(|at| (message, at))
        })
        .map(|(message, at)| (Cow::Borrowed(message), at))
}

/// The first, by position, of what tsc's scanner and parser report as they read the scripts and
/// oxc reads: a scanner error, or a private name in an optional chain.
fn parse_rejection(component: &Component) -> Option<(Cow<'static, str>, u32)> {
    let scanner = grammar::scanner_rejection(component).map(|(message, at)| (message.into(), at));
    let private_name = grammar::optional_private_name(component).map(|at| {
        let message = "An optional chain cannot contain private identifiers.";
        (Cow::Borrowed(message), at)
    });
    match (scanner, private_name) {
        (Some(scanner), Some(private_name)) => Some(if private_name.1 < scanner.1 {
            private_name
        } else {
            scanner
        }),
        (scanner, private_name) => scanner.or(private_name),
    }
}

/// What typescript-eslint does with the scripts when the compiler rejects one.
enum TypescriptEslint<'a> {
    /// It throws this message at this offset.
    Throws(Cow<'a, str>, u32),
    /// It parses them, and the rules read them.
    Parses,
    /// This port cannot tell what it throws.
    Unknown,
}

/// What typescript-eslint does with the first script the compiler rejects.
fn typescript_eslint_verdict<'a>(context: &'a DocumentContext<'_>) -> TypescriptEslint<'a> {
    // svelte-eslint-parser parses the template with the scripts blanked out first, so an error of
    // the template wins over the scripts'.
    let component = match read_as_svelte_eslint_parser(context) {
        Ok(component) => component,
        Err(error) => {
            return TypescriptEslint::Throws(
                Cow::Borrowed(error.message.as_str()),
                error.span.start_offset,
            );
        }
    };
    let errors = &component.script_typescript_errors;
    let Some(error) = rsvelte_typescript_tree::typescript_eslint_error(errors) else {
        return grammar_verdict(component);
    };
    let at = error.typescript_eslint_offset();
    // What tsc reports as it parses comes in source order, and before any check of the tree.
    if let Some((message, first)) = parse_rejection(component)
        && (first < at || error.is_typescript_eslint_check())
    {
        return TypescriptEslint::Throws(message, first);
    }
    // ESLint places a string that stops right after a line break where this port cannot tell once
    // template code follows.
    if (unterminated(error.typescript_code))
        .is_some_and(|open| open.stops_after_line_break(context.source_text(), at))
        && adds_code(component)
    {
        return TypescriptEslint::Unknown;
    }
    // svelte-eslint-parser hands typescript-eslint the template's code after the script's, so
    // what it throws at the script's end depends on that code.
    let inside = component
        .scripts()
        .any(|script| script.content.start_offset <= at && at < script.content.end_offset);
    if !inside {
        return missing_at_the_end(context.source_text(), component, error, at)
            .map_or(TypescriptEslint::Unknown, |(message, end)| {
                TypescriptEslint::Throws(message, end)
            });
    }
    // An error without TypeScript's code is one this port does not know TypeScript's verdict on.
    if error.typescript_code.is_none() {
        return TypescriptEslint::Unknown;
    }
    // An error it does not throw leaves the script to the rules.
    error.typescript_eslint_message().map_or_else(
        || grammar_verdict(component),
        |message| TypescriptEslint::Throws(message, at),
    )
}

/// What TypeScript misses where the last script stops, and where, when no template expression
/// adds code after the script: a `}` at the end of the document, or a name or an expression right
/// after the last token, where tsc reports a missing node at the end of the file. A string or a
/// template left open there runs on through the blanked rest of the document.
fn missing_at_the_end(
    source_text: &str,
    component: &Component,
    error: &SyntaxError,
    at: u32,
) -> Option<(Cow<'static, str>, u32)> {
    let last = component
        .scripts()
        .max_by_key(|script| script.content.end_offset)?;
    let after = source_text.get(at as usize..)?;
    if last.content.end_offset != at {
        return None;
    }
    if let Some(open) = unterminated(error.typescript_code) {
        let message = error.typescript_eslint_message()?;
        return open
            .end(after, adds_code(component))
            .map(|end| (message, at + end));
    }
    if after.contains('{') {
        return None;
    }
    if error.typescript_code == Some(1005)
        && error.diagnostic.message == "Expected `}` but found `EOF`"
    {
        return Some((Cow::Borrowed("'}' expected."), source_text.len() as u32));
    }
    let content = source_text.get(last.content.start_offset as usize..at as usize)?;
    let code = content.trim_end_matches(is_ecmascript_whitespace);
    let end = last.content.start_offset + code.len() as u32;
    let before = |tail: &str| {
        code.strip_suffix(tail)
            .map(|rest| rest.trim_end_matches(is_ecmascript_whitespace))
    };
    // A `.` of a spread or of a number is not a member access.
    if before(".").is_some_and(|rest| !rest.ends_with(|c: char| c == '.' || c.is_ascii_digit())) {
        return Some((Cow::Borrowed("Identifier expected."), end));
    }
    let assigned = |rest: &str| {
        rest.strip_suffix('=')
            .is_some_and(|rest| !rest.ends_with(['=', '!', '<', '>']))
    };
    if assigned(code) || before("(").is_some_and(assigned) {
        return Some((Cow::Borrowed("Expression expected."), end));
    }
    None
}

/// A literal or a comment tsc's scanner leaves open at the end of a script.
#[derive(Clone, Copy)]
enum Unterminated {
    String,
    /// A template or a `/*` comment, which a line break does not end.
    Template,
}

const fn unterminated(code: Option<u32>) -> Option<Unterminated> {
    match code {
        Some(1002) => Some(Unterminated::String),
        Some(1010 | 1160) => Some(Unterminated::Template),
        _ => None,
    }
}

impl Unterminated {
    /// Whether a string stops at `at` in `source_text` right after a line break: one a `\`
    /// escapes, or a U+2028 or U+2029, which does not end it.
    fn stops_after_line_break(self, source_text: &str, at: u32) -> bool {
        let before = source_text
            .get(..at as usize)
            .and_then(|before| before.chars().next_back());
        matches!(self, Self::String) && before.is_some_and(is_ecmascript_line_terminator)
    }

    /// How far past the script it runs in `after`, the rest of the document. svelte-eslint-parser
    /// blanks the markup but keeps its line breaks, and puts template code on a line of its own
    /// after the script, which a template would run into. A string ends at a `\n` or a `\r` only.
    fn end(self, after: &str, template_code: bool) -> Option<u32> {
        match (self, template_code) {
            (Self::String, true) => Some(0),
            (Self::String, false) => {
                let line = after.find(['\n', '\r']);
                Some(line.unwrap_or(after.len()) as u32)
            }
            (Self::Template, true) => None,
            (Self::Template, false) => Some(after.len() as u32),
        }
    }
}

/// Whether the template has code svelte-eslint-parser hands typescript-eslint after the scripts.
fn adds_code(component: &Component) -> bool {
    let tree = &component.javascript;
    tree.expressions().len() > 0
        || tree.declarations().len() > 0
        || tree.patterns().len() > 0
        || tree.parameters().len() > 0
}

/// What typescript-eslint throws from its check of the scripts read as TypeScript.
fn grammar_verdict<'a>(component: &Component) -> TypescriptEslint<'a> {
    let errors =
        (component.script_typescript_errors.iter()).chain(component.javascript.unchecked_errors());
    tree_rejection(component, errors).map_or(TypescriptEslint::Parses, |(message, at)| {
        TypescriptEslint::Throws(message, at)
    })
}

/// What typescript-eslint throws for a module the shared parse rejects.
fn module_rejection<'a>(context: &'a DocumentContext<'_>) -> Option<(Cow<'a, str>, u32)> {
    context
        .get::<rsvelte_typescript_tree::Parsed>()
        .as_ref()
        .err()?;
    let errors = match context.get::<ModuleAsTypeScript>() {
        Ok(module) => {
            let tree = &module.tree;
            let (message, at) = rsvelte_typescript_tree::typescript_eslint_check(
                tree,
                tree.unchecked_errors(),
                [module.root],
            )?;
            return Some((Cow::Borrowed(message), at));
        }
        Err(errors) => errors,
    };
    let error = rsvelte_typescript_tree::typescript_eslint_error(errors)?;
    Some((
        error.typescript_eslint_message()?,
        error.diagnostic.span.start_offset,
    ))
}

mod grammar;
#[cfg(test)]
mod tests;
