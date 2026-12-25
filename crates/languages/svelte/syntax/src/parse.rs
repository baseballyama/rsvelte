//! The template parser: upstream's `1-parse` for Svelte 5 markup, blocks, tags and directives,
//! one instance `<script>`, one `<script module>` and one `<style>`.
//!
//! JavaScript is parsed by oxc in place, into the component's one arena, and the parser, not a
//! brace scan, decides where each expression ends.

mod attribute;
mod block;
mod checked_scripts;
mod directive;
mod element;
mod element_rules;
mod error;
mod fragment;
mod identifier;
mod javascript;
mod loose;
mod module;
mod options;
mod pattern;
mod reading;
mod script;
mod sequence;
mod snippet;
mod tag;
mod template;
mod token;
mod whitespace;

pub use checked_scripts::{CheckedScripts, Languages, checked_scripts};
pub use element_rules::{AUTOCLOSING_CHILDREN, Autoclosing, is_void};
pub use error::ParseError;
pub use javascript::javascript_failure;
pub use module::parse_module;
use oxc_span::SourceType;
use reading::{Markup, Scripts, TextTokens};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::performance::buffer_pool;
use rsvelte_kernel::source::characters::is_ecmascript_whitespace;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::{Tree, TreeBuilder, TypeScriptReader};
use rustc_hash::FxHashSet;
use template::Template;

use crate::syntax_tree::{Component, Range, TemplateNode, TemplateNodeIdentifier, TokenType};

type ParseResult<T> = Result<T, Diagnostic>;

/// How deeply elements and blocks may nest. The official parser stops below 1,000 under Node's
/// default stack.
pub const MAX_NESTING: u32 = 1 << 16;

/// The TypeScript grammar rules oxc checks and acorn-typescript, upstream's parser, does not.
///
/// Upstream compiles each one, such as a class member without an implementation (2390, 2391),
/// or rejects it later: as `typescript_invalid_feature` (1147, 1194, 1276), or an export nothing
/// declares as `export_undefined` (2304). An optional rest parameter (1047) is not one: acorn
/// checks it in some places only, nor is an `await` outside an async function (1308), which acorn
/// reads as the keyword in an enum at the top level.
pub const ACORN_UNCHECKED_TYPESCRIPT_RULES: &[&str] = &[
    "1015", "1016", "1021", "1038", "1051", "1093", "1094", "1095", "1147", "1194", "1221", "1222",
    "1263", "1264", "1276", "2304", "2368", "2390", "2391", "2681", "5085",
];

/// The component, as far as the parsers read it.
///
/// This is not upstream's `parse` verdict. acorn also throws at syntax oxc's parser accepts, such
/// as `yield` as a name, and at what oxc's checker finds later, such as a name declared twice;
/// the trees keep the first of the former, and `rsvelte_svelte_semantic::javascript_error`
/// reports whichever upstream raises first.
///
/// # Errors
///
/// A [`Diagnostic`] at the first syntax error a parser reports in the markup or the scripts,
/// with upstream's code, message and position, or `parse_error` at syntax this parser does not
/// support. A style sheet's error alone is kept on
/// [`Style::sheet`](crate::syntax_tree::Style::sheet); [`crate::fully_parsed`] reports it.
pub fn parse(source_text: &str) -> Result<Component, ParseError> {
    parse_with(
        source_text,
        Scripts::Read,
        Markup::Compiler,
        TextTokens::Words,
    )
}

/// The component as upstream's `parse(source, { loose: true })` reads it, for an editor: an
/// expression that does not parse is an empty identifier, and an element or block left open
/// ends with the component.
///
/// # Errors
///
/// As [`parse`], at what even the loose parser refuses, such as a script's syntax error.
pub fn parse_loose(source_text: &str) -> Result<Component, ParseError> {
    parse_with(source_text, Scripts::Read, Markup::Loose, TextTokens::Words)
}

/// The component as an editor reads it while a tag is typed.
///
/// Its markup reads as [`parse_loose`] reads it and past a `<` with no name or a stray end tag;
/// its scripts read as [`parse_reading_scripts_as_typescript`] reads them.
///
/// # Errors
///
/// As [`parse_loose`], outside the scripts.
pub fn parse_for_editor(source_text: &str) -> Result<Component, ParseError> {
    parse_with(
        source_text,
        Scripts::ReadAsTypeScript,
        Markup::Editor,
        TextTokens::Words,
    )
}

/// The component as svelte2tsx parses it: with each script's content left out, so a script's
/// syntax is TypeScript's to report. Each script's program is empty.
///
/// # Errors
///
/// As [`parse`], for the markup.
pub fn parse_without_scripts(source_text: &str) -> ParseResult<Component> {
    Ok(parse_with(
        source_text,
        Scripts::Left,
        Markup::Compiler,
        TextTokens::Words,
    )?)
}

/// The component as Prettier's Svelte plugin reads it.
///
/// A script the compiler rejects is read as TypeScript, as the plugin's `babel-ts` reads it, and
/// the parse goes on past it. When TypeScript rejects it too, its program is empty and its errors
/// are [`Component::script_typescript_errors`].
///
/// # Errors
///
/// As [`parse`], outside the scripts.
pub fn parse_reading_scripts_as_typescript(source_text: &str) -> Result<Component, ParseError> {
    parse_with(
        source_text,
        Scripts::ReadAsTypeScript,
        Markup::Compiler,
        TextTokens::Words,
    )
}

/// The component as [`parse_reading_scripts_as_typescript`] reads it, with fewer tokens.
///
/// Each text is one token, since the formatter reads no word of it, and so is each script, since
/// the formatter reads a script's tokens and comments from its program.
///
/// Where acorn would stop in a script is not recorded, as Prettier's Svelte plugin never gives a
/// script to acorn.
///
/// # Errors
///
/// As [`parse_reading_scripts_as_typescript`].
pub fn parse_for_formatter(source_text: &str) -> ParseResult<Component> {
    Ok(parse_with(
        source_text,
        Scripts::ReadAsPrettier,
        Markup::Compiler,
        TextTokens::Whole,
    )?)
}

/// The component as svelte-check's checker reads svelte2tsx's output.
///
/// Each script is TypeScript when [`Component::checked_as_typescript`], else JavaScript with
/// JSX, where TypeScript also reads TypeScript syntax and reports it.
///
/// The errors of a script that language rejects are [`Component::script_typescript_errors`],
/// and its program is empty.
///
/// # Errors
///
/// As [`parse`], outside the scripts.
pub fn parse_as_checked(source_text: &str) -> ParseResult<Component> {
    let component = parse_with(
        source_text,
        Scripts::ReadAsChecked,
        Markup::Compiler,
        TextTokens::Words,
    )?;
    // The compiler's language came first; svelte2tsx's can differ only by the script tags.
    let read_as = |component: &Component| {
        [&component.instance, &component.module]
            .into_iter()
            .flatten()
            .any(|script| script.typescript)
    };
    let typescript = component.checked_as_typescript(source_text);
    if read_as(&component) == typescript {
        return Ok(component);
    }
    Ok(parse_as(
        source_text,
        Scripts::ReadAsChecked,
        Markup::Compiler,
        TextTokens::Words,
        typescript,
    )
    .0?)
}

/// The component as svelte-eslint-parser reads it: as
/// [`parse_reading_scripts_as_typescript`], with a self-closing `<script …/>` or `<style …/>`
/// at the root read as a plain element, which the compiler rejects.
///
/// # Errors
///
/// As [`parse_reading_scripts_as_typescript`].
pub fn parse_as_svelte_eslint_parser(source_text: &str) -> ParseResult<Component> {
    Ok(parse_with(
        source_text,
        Scripts::ReadAsTypeScript,
        Markup::SelfClosingBlocks,
        TextTokens::Words,
    )?)
}

fn parse_with(
    source_text: &str,
    scripts: Scripts,
    markup: Markup,
    text_tokens: TextTokens,
) -> Result<Component, ParseError> {
    rsvelte_markup_syntax::script_language::parse_guessing_typescript(source_text, |typescript| {
        parse_as(source_text, scripts, markup, text_tokens, typescript)
    })
}

/// The component, its expressions read as TypeScript or not, and the language its first script
/// element with a `lang` gives it.
fn parse_as(
    source_text: &str,
    scripts: Scripts,
    markup: Markup,
    text_tokens: TextTokens,
    typescript: bool,
) -> (Result<Component, ParseError>, Option<bool>) {
    let mut lang_read = None;
    let mut raised_at = u32::MAX;
    let mut kept = None;
    let parsed = Tree::build_keeping_parts(source_text, |builder| {
        builder.leave_unchecked(&ACORN_UNCHECKED_TYPESCRIPT_RULES);
        builder.read_as_acorn(TypeScriptReader::AcornTypescript);
        let mut parser = Parser {
            // Upstream parses the component without its trailing whitespace, so that is where
            // the input ends; offsets into it are offsets into the document.
            source_text: builder
                .source_text()
                .trim_end_matches(is_ecmascript_whitespace),
            position: 0,
            builder,
            component: Template::new(source_text.len()),
            typescript,
            lang_read: None,
            pending_children: buffer_pool::take_keyed::<Parser<'static, 'static>, _>(),
            unique_names: FxHashSet::default(),
            meta_tags: 0,
            depth: 0,
            scripts,
            markup,
            text_tokens,
            ancestry: Ancestry::default(),
            auto_closed: None,
            kept_error: None,
        };
        // Upstream removes a leading byte order mark before parsing, so no node covers it.
        if source_text.starts_with('\u{feff}') {
            parser.eat_token(TokenType::ByteOrderMark, '\u{feff}'.len_utf8());
        }
        let root = parser.fragment(End::Eof);
        // The trailing whitespace the parser does not read is still a token of the document.
        let read = parser.source_text.len();
        if read < source_text.len() {
            (parser.component.tokens).push(
                TokenType::Whitespace,
                Span::new(read as u32, source_text.len() as u32),
            );
        }
        buffer_pool::give_keyed::<Parser<'static, 'static>, _>(std::mem::take(
            &mut parser.pending_children,
        ));
        lang_read = parser.lang_read;
        let style_error = (parser.component.style.as_ref())
            .and_then(|style| Some((style.sheet.as_ref().err()?.clone(), style.raised_at())));
        let kept_error = parser.kept_error.take();
        let keeps_tree = kept_error.is_some();
        // Upstream throws at the first error it raises; the parser read on past these two. A sheet
        // that starts where a start tag ends is raised after it.
        let first = [kept_error, style_error]
            .into_iter()
            .flatten()
            .min_by_key(|(_, at)| *at);
        kept = first.clone().filter(|_| keeps_tree);
        parser.component.root = root.map_err(|e| {
            let (error, at) = first.unwrap_or_else(|| (acorn_position(e), parser.position as u32));
            raised_at = at;
            error
        })?;
        Ok(parser.component)
    });
    let component = match parsed {
        Ok((javascript, template)) => {
            let component = template.into_component(javascript, typescript);
            match kept {
                Some((error, at)) => Err(ParseError {
                    error,
                    read: component.javascript.clone(),
                    raised_at: at,
                    kept: Some(Box::new(component)),
                }),
                // Upstream reads the options once the template is parsed; a style sheet's error
                // comes first.
                None => match component.style_error().map_or_else(
                    || options::read_options(&component, source_text),
                    |_| Ok(()),
                ) {
                    Ok(()) => Ok(component),
                    Err(error) => Err(ParseError {
                        error,
                        read: component.javascript.clone(),
                        raised_at,
                        kept: None,
                    }),
                },
            }
        }
        Err((error, read)) => Err(ParseError {
            error,
            read,
            raised_at,
            kept: None,
        }),
    };
    (component, lang_read)
}

/// Whether `offset` is in the content of a `<script>` element, which svelte-eslint-parser
/// parses itself.
#[must_use]
pub fn in_script_content(source_text: &str, offset: u32) -> bool {
    script::in_script_content(source_text, offset as usize)
}

/// oxc's error, under the code and in the words upstream gives a JavaScript syntax error. It
/// keeps oxc's range, which the parser reads; [`parse`] reports Acorn's position.
#[cold]
fn javascript_error(e: Diagnostic) -> Diagnostic {
    let Diagnostic { message, span, .. } = e;
    svelte_error("js_parse_error", message, span)
}

/// Acorn reports a JavaScript syntax error at a position, not a range.
#[cold]
fn acorn_position(mut e: Diagnostic) -> Diagnostic {
    if e.code == "js_parse_error" {
        e.span = Span::new(e.span.start_offset, e.span.start_offset);
    }
    e
}

/// Upstream's error `code`; an error of this parser's own, `parse_error`, has no docs page.
#[cold]
fn svelte_error(
    code: &'static str,
    message: impl AsRef<str> + Into<String>,
    span: Span,
) -> Diagnostic {
    if code == "parse_error" {
        Diagnostic::error(code, message.into(), span)
    } else {
        crate::svelte_diagnostics::error(code, message, span)
    }
}

/// How a start tag ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StartTagEnd {
    /// `>`
    Close,
    /// `/>`
    SelfClose,
    /// Not at all, which only the loose parser reads.
    Open,
}

/// Where an element or block ends.
#[derive(Clone, Copy)]
struct Close {
    end: u32,
    /// The component ends inside it, which only the loose parser reads.
    left_open: bool,
}

/// What closes the fragment being read.
#[derive(Clone, Copy)]
enum End<'a> {
    Eof,
    /// The children of the element or block that starts at `start`.
    Tag {
        name: &'a str,
        regular: bool,
        start: u32,
    },
    Block {
        start: u32,
    },
}

struct Parser<'a, 'b> {
    /// The component's text, in the arena.
    source_text: &'a str,
    position: usize,
    builder: &'b mut TreeBuilder<'a>,
    component: Template,
    /// Whether expressions parse as TypeScript, before a script element says.
    typescript: bool,
    /// The language of the first script element with a `lang`, once one is read.
    lang_read: Option<bool>,
    pending_children: Vec<TemplateNodeIdentifier>,
    /// Upstream's `unique_names` for the start tag being read.
    unique_names: FxHashSet<(attribute::Unique, &'a str)>,
    /// The root-only meta tags read so far, one bit each; upstream allows each once.
    meta_tags: u8,
    /// How many fragments are open.
    depth: u32,
    scripts: Scripts,
    markup: Markup,
    text_tokens: TextTokens,
    ancestry: Ancestry,
    /// Upstream's `last_auto_closed_tag`.
    auto_closed: Option<AutoClosed<'a>>,
    /// The first error raised with the tree left whole, and how far the parser had read.
    kept_error: Option<(Diagnostic, u32)>,
}

/// The latest element a start tag closed, kept until an end tag closes one of the elements that
/// were open around it.
#[derive(Clone, Copy)]
struct AutoClosed<'a> {
    name: &'a str,
    /// The start tag that closed it.
    by: &'a str,
    /// How many fragments were open around it.
    depth: u32,
}

/// What upstream reads off the open elements around the fragment being read.
#[derive(Clone, Copy, Default)]
struct Ancestry {
    /// Upstream's `parent_is_head`: the nearest `<svelte:head>`, element or component is
    /// `<svelte:head>`.
    head: bool,
    /// Upstream's `parent_is_shadowroot_template`: an element has `shadowrootmode`.
    shadow_root: bool,
}

impl<'a> Parser<'a, '_> {
    /// How the component's JavaScript parses.
    const fn source_type(&self) -> SourceType {
        if self.typescript {
            SourceType::ts().with_module(true)
        } else {
            SourceType::mjs()
        }
    }

    /// Whether this reads as upstream's loose parser does.
    const fn loose(&self) -> bool {
        matches!(self.markup, Markup::Loose | Markup::Editor)
    }

    /// Whether this reads past what even the loose parser refuses, for an editor.
    fn editor(&self) -> bool {
        self.markup == Markup::Editor
    }

    /// Upstream's error `code` at the current position.
    #[cold]
    fn err<T>(&self, code: &'static str, message: impl std::fmt::Display) -> ParseResult<T> {
        let at = self.position.min(self.source_text.len()) as u32;
        Self::err_at(Span::new(at, at), code, message)
    }

    #[cold]
    fn err_at<T>(
        span: Span,
        code: &'static str,
        message: impl std::fmt::Display,
    ) -> ParseResult<T> {
        Err(svelte_error(code, message.to_string(), span))
    }

    /// Upstream's `expected_token`, which its `eat(token, true)` raises.
    #[cold]
    fn expected_token<T>(&self, token: &str) -> ParseResult<T> {
        self.err("expected_token", format_args!("Expected token {token}"))
    }

    /// Upstream `match_bracket`'s error for the brackets that start here.
    #[cold]
    fn unmatched<T>(&self, why: identifier::Unmatched) -> ParseResult<T> {
        let at = |offset: usize| {
            let at = (self.position + offset) as u32;
            Span::new(at, at)
        };
        match why {
            identifier::Unmatched::End => self.unexpected_eof(),
            identifier::Unmatched::Quote(offset) => Self::err_at(
                at(offset),
                "unterminated_string_constant",
                "Unterminated string constant",
            ),
            identifier::Unmatched::Bracket {
                at: offset,
                expected,
            } => Self::err_at(
                at(offset),
                "expected_token",
                format_args!("Expected token {}", char::from(expected)),
            ),
        }
    }

    /// Upstream's `unexpected_eof`, at the end of the input.
    #[cold]
    fn unexpected_eof<T>(&self) -> ParseResult<T> {
        let end = self.source_text.len() as u32;
        Self::err_at(
            Span::new(end, end),
            "unexpected_eof",
            "Unexpected end of input",
        )
    }

    fn rest(&self) -> &'a str {
        &self.source_text[self.position..]
    }

    fn peek(&self) -> Option<u8> {
        self.source_text.as_bytes().get(self.position).copied()
    }

    fn skip_ws(&mut self) {
        let start_offset = self.position;
        self.position += whitespace::whitespace_len(self.rest());
        self.token(TokenType::Whitespace, start_offset);
    }

    /// Upstream's `require_whitespace`, over the input without its trailing whitespace.
    fn require_ws(&mut self) -> ParseResult<()> {
        if self.position >= self.source_text.len()
            || !self.rest().starts_with(is_ecmascript_whitespace)
        {
            return self.err("expected_whitespace", "Expected whitespace");
        }
        self.skip_ws();
        Ok(())
    }

    fn push_node(&mut self, node: TemplateNode) -> TemplateNodeIdentifier {
        self.component.nodes.push(node);
        (self.component.nodes.len() - 1) as TemplateNodeIdentifier
    }

    /// `node`, an element or block that ends as `close` says.
    fn push_closed(&mut self, node: TemplateNode, close: Close) -> TemplateNodeIdentifier {
        let node = self.push_node(node);
        if close.left_open {
            self.component.left_open.push(node);
        }
        node
    }

    fn finish_children(&mut self, children_start: usize) -> Range {
        let start = self.component.children.len() as u32;
        self.component
            .children
            .extend_from_slice(&self.pending_children[children_start..]);
        self.pending_children.truncate(children_start);
        Range {
            start,
            len: self.component.children.len() as u32 - start,
        }
    }

    const fn empty_range(&self) -> Range {
        Range {
            start: self.component.children.len() as u32,
            len: 0,
        }
    }
}
