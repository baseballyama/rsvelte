//! Formats a component the way prettier-plugin-svelte 4.x does.
//!
//! [`Options`] names every option that changes the output; a value this port does not print yet
//! is an [`Unsupported`] error, never the default's output.
//!
//! The functions below port the plugin's `print`, `printChildren`, `printSvelteBlockChildren` and
//! its node helpers one to one, including the order in which it trims text nodes while printing:
//! the plugin mutates the text of its tree as it goes, and this port keeps that state in a side
//! table (`text`) instead of mutating the shared, immutable component.
//!
//! Script and expression bodies go through `oxc_formatter`, style bodies through
//! `oxc_formatter_css`, and oxc's printer prints the whole document. Anything this port does not
//! cover is an [`Unsupported`] error, never an approximation.

use std::borrow::Cow;
use std::sync::Arc;

use oxc_allocator::{Allocator, ArenaVec};
use oxc_formatter::JsFormatOptions;
use oxc_formatter_core::{
    CoreFormatOptions, FormatElement, FormatState, Formatter, IndentStyle, Interned, LineEnding,
};
use rsvelte_document_printer::{DocumentContext, Embedding, write};
use rsvelte_kernel::diagnostics::{Diagnostic, Unsupported};
use rsvelte_kernel::source::characters::is_ecmascript_whitespace;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::{
    Attribute, AttributeKind, AttributeValue, Component, Part, Script, TagAttributes, TemplateNode,
    TemplateNodeIdentifier, TokenType, decode_attribute,
};
use rsvelte_typescript_format::options::{indent_width, line_width};
use rsvelte_typescript_tree::SyntaxError;

use crate::options::{EndOfLine, Options, unported};

type R<T> = Result<T, Unsupported>;

/// One of Prettier's lines, or nothing, where a separator goes.
type Line = fn(&mut Formatter<'_, '_, DocumentContext>);

const fn nothing(_: &mut Formatter<'_, '_, DocumentContext>) {}

/// # Errors
///
/// [`Unsupported`] if the component holds a construct this formatter does not print, or a
/// flat-only layout that does not fit.
/// `rejected` are the errors a module rejects that the parsers do not report, in source order,
/// which the plugin's parse of a script may fail on.
pub(crate) fn print_component(
    c: &Component,
    source_text: &str,
    options: &Options,
    rejected: &[SyntaxError],
) -> R<String> {
    if let Some(name) = unported(options) {
        return Err(Unsupported::nowhere(name));
    }
    // Prettier sets a byte order mark aside before formatting and puts it back after.
    let (bom, text) = source_text
        .strip_prefix('\u{FEFF}')
        .map_or(("", source_text), |text| ("\u{FEFF}", text));
    if options.require_pragma && !has_pragma(text) {
        return Ok(source_text.to_owned());
    }
    if text.trim_matches(is_ecmascript_whitespace).is_empty() {
        return Ok(bom.to_owned());
    }
    // Prettier reads every line ending as `\n` before it parses, so the tree of the source, whose
    // spans hold the `\r`s, cannot serve; the line ending is still guessed from the source.
    if let Some(first) = source_text.find('\r') {
        let normalized = line_endings::Normalized::new(source_text);
        let lone = (source_text.match_indices('\r').map(|(i, _)| i))
            .find(|&i| !source_text[i + 1..].starts_with('\n'));
        let at = lone.unwrap_or(first) as u32;
        // Where the line feed breaks the parse, Prettier's parse fails too, with its own error.
        let reparsed = parsed(&normalized.text).map_err(|_parse_error| {
            Unsupported::at(
                if lone.is_some() {
                    "a carriage return without a line feed"
                } else {
                    "a line ending that parses otherwise as a line feed"
                },
                Span::new(at, at + 1),
            )
        })?;
        let rejected = module_syntax_errors(&reparsed, &normalized.text);
        let options = Options {
            end_of_line: match options.end_of_line {
                EndOfLine::Auto => guess_end_of_line(text),
                other => other,
            },
            ..options.clone()
        };
        return print_component(&reparsed, &normalized.text, &options, &rejected).map_err(
            |u| match u.source_location.span() {
                Some(span) => Unsupported::at(u.what, normalized.original(span)),
                None => u,
            },
        );
    }
    let readings = unparsed::readings(c, source_text, rejected)?;
    awaits::refuse_misread_awaits(c, source_text, &readings)?;

    let core = core_options(options)?;
    let printed = rsvelte_typescript_tree::with_scratch_arena(|allocator| {
        print(c, options, source_text, text, core, readings, allocator)
    })?;
    let eol = match options.end_of_line {
        EndOfLine::Lf => "\n",
        EndOfLine::Crlf => "\r\n",
        EndOfLine::Cr => "\r",
        EndOfLine::Auto => match guess_end_of_line(text) {
            EndOfLine::Crlf => "\r\n",
            EndOfLine::Cr => "\r",
            _ => "\n",
        },
    };
    // Prettier's printer writes every `\n` as the chosen line ending.
    let mut printed = if eol == "\n" {
        printed
    } else {
        printed.replace('\n', eol)
    };
    if !bom.is_empty() {
        printed.insert_str(0, bom);
    }
    Ok(printed)
}

/// The component as the plugin reads it, as
/// [`rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript`] does.
pub(crate) fn parsed(source_text: &str) -> Result<Component, Diagnostic> {
    rsvelte_svelte_syntax::parse::parse_for_formatter(source_text)
}

/// `guessEndOfLine`: the first line ending decides.
fn guess_end_of_line(text: &str) -> EndOfLine {
    match text.find('\r') {
        Some(i) if text[i + 1..].starts_with('\n') => EndOfLine::Crlf,
        Some(_) => EndOfLine::Cr,
        None => EndOfLine::Lf,
    }
}

/// Prints `text`, the source without its byte order mark, with arena trees built in `allocator`.
fn print(
    c: &Component,
    options: &Options,
    source_text: &str,
    text: &str,
    core: CoreFormatOptions,
    readings: unparsed::Readings,
    allocator: &Allocator,
) -> R<String> {
    let sorter = (options.tailwind.as_ref()).map(crate::tailwind::Tailwind::session_sorter);
    let embedding = Embedding::with_tailwind_sorter(allocator, core, sorter);
    let mut state: FormatState<'_, DocumentContext> = embedding.state();
    let mut f = Printer {
        c,
        options,
        source_text,
        out: Formatter::new(&mut state),
        printed: Vec::new(),
        embedder: javascript::Embedder {
            embedding,
            typescript: is_typescript(c, source_text),
            options: javascript_options(options, core),
            kept: Vec::new(),
            dropped: Vec::new(),
        },
        text: vec![None; c.nodes.len()],
        in_pre: false,
        preserve_whitespace: c
            .svelte_option_flag(source_text, "preserveWhitespace")
            .unwrap_or(false),
        last_in_block: None,
        ignore: Ignore::default(),
        readings,
        comments: (c.tokens.iter())
            .filter(|t| t.kind == TokenType::JavaScriptComment)
            .map(|t| t.span)
            .collect(),
    };
    f.top_level()?;
    refuse_lost_comments(&f.comments, &mut f.embedder.kept, &mut f.embedder.dropped)?;
    let elements = f.out.into_vec();
    // Room for output a quarter longer than its source, so the buffer seldom grows.
    (f.embedder.embedding).finish(elements, text.len() + text.len() / 4)
}

/// The options oxc's printer and formatters share.
fn core_options(options: &Options) -> R<CoreFormatOptions> {
    let tab_width = indent_width(options.tab_width)
        .ok_or_else(|| Unsupported::nowhere("a `tabWidth` oxc's formatter does not take"))?;
    let line_width = line_width(options.print_width)
        .ok_or_else(|| Unsupported::nowhere("a `printWidth` oxc's formatter does not take"))?;
    Ok(CoreFormatOptions {
        indent_style: if options.use_tabs {
            IndentStyle::Tab
        } else {
            IndentStyle::Space
        },
        indent_width: tab_width,
        line_width,
        line_ending: LineEnding::Lf,
    })
}

/// Prettier's options for the JavaScript in the component, laid out as the component is, and
/// oxfmt's own that oxfmt applies to it.
fn javascript_options(options: &Options, core: CoreFormatOptions) -> JsFormatOptions {
    JsFormatOptions {
        indent_style: core.indent_style,
        indent_width: core.indent_width,
        line_width: core.line_width,
        line_ending: core.line_ending,
        sort_imports: options.sort_imports.clone(),
        jsdoc: options.jsdoc.clone(),
        sort_tailwindcss: (options.tailwind.as_ref())
            .map(|tailwind| Arc::clone(&tailwind.javascript)),
        ..options.script().style()
    }
}

/// The plugin's `langTsRegex` (`/\slang=["']?ts["']?/`) on a `<script>` tag: its value starts
/// with `ts`.
fn is_typescript(c: &Component, source_text: &str) -> bool {
    c.scripts().any(|script| {
        script.attributes.iter().any(|&(name, value)| {
            name.text(source_text) == "lang"
                && value.is_some_and(|v| v.text(source_text).starts_with("ts"))
        })
    })
}

/// The parser the plugin reads a script's body with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScriptParser {
    BabelTypescript,
    Typescript,
    Json,
}

impl ScriptParser {
    /// Whether it throws on whitespace between tokens that ECMAScript does not allow: Babel,
    /// which reads JSON too, does, and typescript-estree reads it as tsc does.
    fn throws_on_non_ecmascript_whitespace(self) -> bool {
        self != Self::Typescript
    }
}

/// The plugin's `getLangAttribute`: the decoded text of `lang`, else `type`, without a `text/`
/// prefix, with the attribute's name.
fn tag_language<'s>(
    attributes: &[TagAttributes],
    source_text: &'s str,
) -> Option<(Span, Cow<'s, str>)> {
    let value = |name: &str| {
        attributes
            .iter()
            .find(|(n, _)| n.text(source_text) == name)
            .and_then(|&(n, v)| Some((n, decode_attribute(v?.text(source_text)))))
            .filter(|(_, v)| !v.is_empty())
    };
    let (at, language) = value("lang").or_else(|| value("type"))?;
    Some((
        at,
        match language {
            Cow::Borrowed(l) => Cow::Borrowed(l.strip_prefix("text/").unwrap_or(l)),
            Cow::Owned(l) => Cow::Owned(l.strip_prefix("text/").unwrap_or(&l).to_owned()),
        },
    ))
}

/// The plugin's `isTypeScript` and `isJSON`: the language is `typescript` or `ts`, or ends in
/// `json` or `importmap`. Any other script goes to `babel-ts`.
fn script_parser(attributes: &[TagAttributes], source_text: &str) -> ScriptParser {
    match tag_language(attributes, source_text) {
        Some((_, lang)) if matches!(&*lang, "typescript" | "ts") => ScriptParser::Typescript,
        Some((_, lang)) if lang.ends_with("json") || lang.ends_with("importmap") => {
            ScriptParser::Json
        }
        _ => ScriptParser::BabelTypescript,
    }
}

fn in_typescript(script: &Script, source_text: &str) -> bool {
    script_parser(&script.attributes, source_text) == ScriptParser::Typescript
}

/// The top-level scripts the plugin reads as JavaScript or TypeScript.
fn javascript_scripts<'c>(
    c: &'c Component,
    source_text: &'c str,
) -> impl Iterator<Item = &'c Script> {
    (c.scripts())
        .filter(move |script| script_parser(&script.attributes, source_text) != ScriptParser::Json)
}

/// The plugin's `hasPragma`: `/^\s*<!--\s*@(format|prettier)\W/`.
fn has_pragma(text: &str) -> bool {
    let Some(rest) = text
        .trim_start_matches(is_ecmascript_whitespace)
        .strip_prefix("<!--")
    else {
        return false;
    };
    let Some(rest) = rest
        .trim_start_matches(is_ecmascript_whitespace)
        .strip_prefix('@')
    else {
        return false;
    };
    ["format", "prettier"].iter().any(|word| {
        rest.strip_prefix(word)
            .and_then(|r| r.chars().next())
            .is_some_and(|c| !(c.is_ascii_alphanumeric() || c == '_'))
    })
}

/// A JavaScript comment outside the code the output keeps as text, which the template printer
/// does not place: around an expression (`{/* a */ b}`) or between a tag's attributes
/// (`<A // b={1}>`, only a token), it would be lost.
///
/// `comments` are in source order; `kept` and `dropped` are sorted here, `dropped` stably so the
/// first reason given for a comment wins.
fn refuse_lost_comments(
    comments: &[Span],
    kept: &mut [Span],
    dropped: &mut [(Span, &'static str)],
) -> R<()> {
    let key = |s: &Span| (s.start_offset, s.end_offset);
    kept.sort_unstable_by_key(key);
    dropped.sort_by_key(|(s, _)| key(s));
    let (mut next, mut reach) = (0, None);
    for &comment in comments {
        let first = dropped.partition_point(|(d, _)| key(d) < key(&comment));
        if let Some(&(d, why)) = dropped.get(first)
            && d == comment
        {
            return Err(Unsupported::at(why, comment));
        }
        // The furthest end of a kept span that starts at or before the comment.
        while let Some(s) = kept.get(next)
            && s.start_offset <= comment.start_offset
        {
            reach = reach.max(Some(s.end_offset));
            next += 1;
        }
        if reach.is_none_or(|end| end < comment.end_offset) {
            return Err(Unsupported::at(
                "comments in the template's JavaScript",
                comment,
            ));
        }
    }
    Ok(())
}

/// The component outlives the arena its layouts are built in, so they may borrow its trees.
struct Printer<'a: 'x, 'd, 'x> {
    c: &'a Component,
    options: &'a Options,
    source_text: &'a str,
    /// The document's elements so far, in order.
    out: Formatter<'d, 'x, DocumentContext>,
    /// The root's `<script>` and `<style>` tags, printed before the markup they are placed in.
    printed: Vec<FormatElement<'x>>,
    embedder: javascript::Embedder<'x>,
    /// The plugin's mutable `raw` of each text node, once it differs from the source.
    text: Vec<Option<Cow<'a, str>>>,
    /// The plugin's `isPreTagContent(path)`.
    in_pre: bool,
    /// `<svelte:options preserveWhitespace>`, under which Svelte keeps an element's edge
    /// whitespace.
    preserve_whitespace: bool,
    /// The last child, ignoring blank text, of the block element being printed.
    last_in_block: Option<TemplateNodeIdentifier>,
    ignore: Ignore,
    /// How the plugin's parsers read the top-level scripts.
    readings: unparsed::Readings,
    /// Every JavaScript comment's span, in order.
    comments: Vec<Span>,
}

impl<'x> Printer<'_, '_, 'x> {
    /// What `write` writes, as one element.
    fn layout(
        &mut self,
        write: impl FnOnce(&mut Formatter<'_, 'x, DocumentContext>),
    ) -> FormatElement<'x> {
        FormatElement::Interned(Interned::new(self.out.format_to_vec(write)))
    }

    /// What `write` writes, taken back off the elements as one, for a part placed later.
    fn captured(&mut self, write: impl FnOnce(&mut Self) -> R<()>) -> R<FormatElement<'x>> {
        let start = self.out.elements().len();
        write(self)?;
        let layout =
            ArenaVec::from_iter_in(self.out.elements()[start..].iter().cloned(), &self.out);
        self.out.replace_end(start, &[]);
        Ok(FormatElement::Interned(Interned::new(layout)))
    }
}

/// Prettier's `replaceEndOfLine(text, literalline)`: the lines of `text` with a literal line
/// between each two.
fn literal_lines(f: &mut Formatter<'_, '_, DocumentContext>, text: &str) {
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            write::literalline(f);
        }
        write::text(f, line);
    }
}

impl Printer<'_, '_, '_> {
    /// Whether a JavaScript comment starts inside `span`.
    fn holds_comment(&self, span: Span) -> bool {
        let i = self
            .comments
            .partition_point(|c| c.start_offset < span.start_offset);
        self.comments
            .get(i)
            .is_some_and(|c| c.start_offset < span.end_offset)
    }
}

/// The plugin's `ignoreNext` and `ignoreRange`.
#[derive(Default)]
struct Ignore {
    /// A `prettier-ignore` comment was printed, so the next sibling that is not blank text keeps
    /// its source.
    next: bool,
    /// Between a root `prettier-ignore-start` and `prettier-ignore-end`: each node keeps its
    /// source.
    range: bool,
}

/// Whether Svelte parses an element as a `RegularElement`, which is all the plugin asks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ElementKind {
    Regular,
    /// A component, a `svelte:` element, a `<slot>` or a `<title>` in `<svelte:head>`.
    Other,
}

mod attributes;
mod awaits;
mod blocks;
mod children;
mod elements;
mod embed;
mod expressions;
mod javascript;
mod line_endings;
mod patterns;
mod tree;
mod unparsed;
mod whitespace;

#[cfg(test)]
mod tests;

/// The errors a module rejects in `c`, in source order, outside the artifact database.
pub(crate) fn module_syntax_errors(c: &Component, source_text: &str) -> Vec<SyntaxError> {
    (rsvelte_svelte_semantic::resolve_alone(c, source_text).semantic())
        .javascript_syntax_errors()
        .to_vec()
}
