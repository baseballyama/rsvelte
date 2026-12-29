//! The JavaScript and TypeScript in a component, formatted by `oxc_formatter` as the plugin has
//! Prettier format each part from its text: from the component's tree where that is the tree the
//! text parses to, and else from the text.

use oxc_allocator::ArenaVec;
use oxc_ast::ast::{Expression, Program};
use oxc_formatter::{
    ExpressionLayout, ExpressionRoot, HostSequence, JsEmbeddedIn, JsFormatOptions, JsRoot,
    ProgramLayout, ProgramSemicolons, QuoteStyle,
};
use oxc_formatter_core::{FormatElement, LineMode, Tag};
use oxc_span::SourceType;
use rsvelte_document_printer::{Embedding, write};
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::ProgramIdentifier;

use super::{Component, Printer, R, SyntaxError, Unsupported};

/// The embedded parts and how this component's JavaScript formats.
pub(super) struct Embedder<'x> {
    pub(super) embedding: Embedding<'x>,
    /// The plugin parses with TypeScript when any `<script>` says `lang="ts"`.
    pub(super) typescript: bool,
    pub(super) options: JsFormatOptions,
    /// The source the output keeps the comments of: what oxc formatted from its text, and what
    /// is printed as it is.
    pub(super) kept: Vec<Span>,
    /// The comments the plugin leaves out of every part it prints, each with why. Deleting a
    /// comment loses the user's code, so each is refused.
    pub(super) dropped: Vec<(Span, &'static str)>,
}

/// The plugin's adjustments to a part: `forceSingleQuote` inside a quoted attribute,
/// `forceSingleLine` in a block's head, and `removeParentheses` around a `bind:` sequence; and how
/// the host reads a `/` the code starts with.
#[derive(Clone, Copy, Default)]
pub(super) struct Adjust {
    pub(super) single_quote: bool,
    pub(super) single_line: bool,
    pub(super) remove_parentheses: bool,
    pub(super) leading_slash: LeadingSlash,
}

/// How the host reads a `/` at the start of the code.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum LeadingSlash {
    /// As code.
    #[default]
    Code,
    /// As a block's closing tag (Svelte's `{/if}`), unless a comment starts there: code that
    /// starts with a regular expression prints in parentheses.
    ClosesBlock,
}

/// How a part is parsed and printed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// A template expression, which the plugin parses as `(…\n)`.
    Expression,
    /// A `<script>`'s statements.
    Script,
    /// A statement in the template (`{let a = 1}`).
    Statement,
}

impl<'a, 'x> Printer<'a, '_, 'x> {
    /// The source in `span` formatted as `part`, as the plugin's `embed` adjusts it.
    pub(super) fn embed(&mut self, span: Span, part: Part, adjust: Adjust) -> R<FormatElement<'x>> {
        self.embed_parsed(span, None, part, adjust)
    }

    /// [`Self::embed`] of a template expression, whose tree in the component is `parsed`.
    pub(super) fn embed_expression(
        &mut self,
        span: Span,
        parsed: &'a Expression<'a>,
        adjust: Adjust,
    ) -> R<FormatElement<'x>> {
        self.embed_parsed(span, Some(parsed), Part::Expression, adjust)
    }

    fn embed_parsed(
        &mut self,
        span: Span,
        parsed: Option<&'a Expression<'a>>,
        part: Part,
        adjust: Adjust,
    ) -> R<FormatElement<'x>> {
        let text = span.text(self.source_text);
        let sequence = if adjust.remove_parentheses {
            HostSequence::Values
        } else {
            HostSequence::Code
        };
        let quote = adjust.single_quote;
        let ir = self.format_javascript(text, parsed, span, (part, sequence), quote)?;
        // Prettier's `removeLines` means flat; its expanded states that survive it are a quirk.
        let ir = if adjust.single_line {
            let mut ir = ir;
            break_after_line_comments(&mut ir);
            self.embedder.embedding.remove_soft_lines(ir)
        } else {
            ir
        };
        let in_parens = adjust.leading_slash == LeadingSlash::ClosesBlock && starts_with_regex(&ir);
        let e = Embedding::kept(ir);
        Ok(if in_parens { self.in_parentheses(e) } else { e })
    }

    /// `(e)`.
    pub(super) fn in_parentheses(&mut self, e: FormatElement<'x>) -> FormatElement<'x> {
        write::layout(&mut self.out, |f| {
            write::lit(f, "(");
            f.write_element(e);
            write::lit(f, ")");
        })
    }

    /// `text`, the code at `span`, formatted as `part`; from `parsed`, the component's tree of
    /// the expression it is, where that tree is the one the formatter would parse. `sequence` is
    /// how an expression reads at its root.
    pub(super) fn format_javascript(
        &mut self,
        text: &str,
        parsed: Option<&'a Expression<'a>>,
        span: Span,
        (part, sequence): (Part, HostSequence),
        single_quote: bool,
    ) -> R<ArenaVec<'x, FormatElement<'x>>> {
        let parsed = parsed.filter(|_| self.parse_is_the_formatters(span));
        let embedder = &self.embedder;
        let source_type = if part == Part::Script || embedder.typescript {
            // A script without `lang="ts"` goes to Prettier's `babel-ts`.
            SourceType::ts()
        } else {
            // Prettier's `babel` reads JSX.
            SourceType::mjs().with_jsx(true)
        }
        // Prettier reads a component's code as a module, so `await` is an operator.
        .with_module(true);
        let mut options = embedder.options.clone();
        // oxfmt formats only the scripts; the plugin formats the template's code with Prettier.
        if part != Part::Script {
            options.sort_imports = None;
            options.jsdoc = None;
            options.sort_tailwindcss = None;
        }
        if single_quote {
            options.quote_style = QuoteStyle::Single;
        }
        let expression = ExpressionRoot {
            layout: ExpressionLayout::Bare,
            tailwind_classes: false,
            ends_at_double_brace: false,
            reads_as_statements: false,
            sequence,
            regex_start_in_parens: false,
            without_parent: true,
            in_jsx_braces: false,
            host_suffix: 0,
        };
        let root = match part {
            Part::Expression => JsRoot::Expression(expression),
            Part::Script | Part::Statement => JsRoot::Program {
                semicolons: ProgramSemicolons::AsOptions,
                layout: ProgramLayout::Bare,
            },
        };
        // The tree decided about U+0085 and U+200B already, as the plugin's parser reads them.
        let embedded_in = JsEmbeddedIn {
            keeps_recovered: Some(keeps_recovered),
            whitespace_beyond_ecmascript: true,
            ..JsEmbeddedIn::default()
        };
        let session = embedder.embedding.session();
        let format = |source_type| {
            oxc_formatter::format_to_ir(
                session,
                text,
                source_type,
                options.clone(),
                root,
                embedded_in,
                None,
            )
        };
        let ir = match parsed {
            Some(parsed) => oxc_formatter::expression_to_ir(
                session,
                parsed,
                self.source_text,
                &[],
                span.start_offset as usize..span.end_offset as usize,
                source_type,
                options,
                expression,
                embedded_in,
            ),
            // Both of the plugin's script parsers read JSX where TypeScript alone fails.
            None => match format(source_type) {
                Err(_) if part == Part::Script => format(source_type.with_jsx(true)),
                formatted => formatted,
            },
        };
        #[expect(
            clippy::map_err_ignore,
            reason = "oxc's diagnostic points into the text it wraps, not the component"
        )]
        let ir =
            ir.map_err(|_| Unsupported::at("code that oxc's formatter does not format", span))?;
        self.embedder.kept.push(span);
        Ok(ir.ir)
    }

    /// Whether the component's tree of the code at `span` is the one the formatter's parse of
    /// its text gives: read in the formatter's language and without an error. A comment there
    /// sends the code to the parse too, since oxc marks a comment by the text around it, which
    /// can differ between the component and the plugin's `(…\n)`.
    fn parse_is_the_formatters(&self, span: Span) -> bool {
        self.c.typescript == self.embedder.typescript
            && !self.holds_comment(span)
            && script_errors(self.c, span).next().is_none()
    }
}

impl<'x> Printer<'_, '_, 'x> {
    /// The statements of the `<script>` whose body is `span`, from the program the component's
    /// parse already holds.
    pub(super) fn format_script(
        &mut self,
        program: ProgramIdentifier,
        span: Span,
    ) -> R<ArenaVec<'x, FormatElement<'x>>> {
        let c = self.c;
        let program = c.javascript.get_program(program);
        // The errors oxc's parser recovered from, which the formatter would have read again.
        let whole = script_errors(c, span).all(|error| {
            recovered_whole(
                error.typescript_code,
                error.diagnostic.span.start_offset,
                program,
            )
        });
        let unformatted = || Unsupported::at("code that oxc's formatter does not format", span);
        if !whole {
            return Err(unformatted());
        }
        #[expect(
            clippy::map_err_ignore,
            reason = "oxc's diagnostic says what the refusal says"
        )]
        let ir = oxc_formatter::program_to_ir(
            self.embedder.embedding.session(),
            program,
            span.start_offset as usize..span.end_offset as usize,
            self.embedder.options.clone(),
            JsRoot::Program {
                semicolons: ProgramSemicolons::AsOptions,
                layout: ProgramLayout::Bare,
            },
            JsEmbeddedIn::default(),
        )
        .map_err(|_| unformatted())?;
        self.embedder.kept.push(span);
        Ok(ir.ir)
    }
}

impl<'x> Printer<'_, '_, 'x> {
    /// A snippet's `name(…)`, which the plugin formats as `function name(…) {}` and then takes
    /// the `function ` and the body off.
    pub(super) fn snippet_signature(&mut self, head: Span) -> R<FormatElement<'x>> {
        let text = format!("function {} {{}}", head.text(self.source_text));
        let mut ir = self.format_javascript(
            &text,
            None,
            head,
            (Part::Statement, HostSequence::Code),
            false,
        )?;
        if !strip_function(&mut ir) {
            return Err(Unsupported::at(
                "a snippet head that oxc prints another way",
                head,
            ));
        }
        Ok(Embedding::kept(ir))
    }
}

/// tsc's codes of the errors after which oxc's recovered program prints as Prettier prints the
/// code, measured on the samples in the tests: a recovered program can drop nodes or panic the
/// printer.
const RECOVERED_WHOLE: [u32; 23] = [
    1013, 1015, 1016, 1029, 1038, 1039, 1049, 1051, 1093, 1094, 1095, 1108, 1147, 1194, 1222, 1232,
    1233, 1257, 1308, 2368, 2681, 5085, 18010,
];

/// Whether oxc's `program` recovered from an error of tsc's `code` at `at` holds all of the code.
/// A function declared as a statement's body and a regular expression's pattern, which oxc reports
/// without a code, stay in it.
fn recovered_whole(code: Option<u32>, at: u32, program: &Program<'_>) -> bool {
    code.map_or_else(
        || {
            rsvelte_typescript_tree::function_as_body(program, at).is_some()
                || rsvelte_typescript_tree::in_pattern(program, at)
        },
        |code| RECOVERED_WHOLE.contains(&code),
    )
}

/// [`recovered_whole`] for oxc's `error`, which the formatter's parse reported.
fn keeps_recovered(error: &oxc_diagnostics::OxcDiagnostic, program: &Program<'_>) -> bool {
    match (error.code.scope.as_deref(), error.code.number.as_deref()) {
        (Some("TS"), number) => (number.and_then(|number| number.parse().ok()))
            .is_some_and(|code| recovered_whole(Some(code), 0, program)),
        (_, None) => (error.labels.first())
            .is_some_and(|label| recovered_whole(None, label.offset(), program)),
        _ => false,
    }
}

/// Takes `function ` off the start of a function declaration's layout and ` {}` off its end.
fn strip_function(ir: &mut ArenaVec<'_, FormatElement<'_>>) -> bool {
    let Some(end) = last_content(ir) else {
        return false;
    };
    if !(end >= 1 && is_token(&ir[end], "}") && is_token(&ir[end - 1], "{")) {
        return false;
    }
    // oxc writes a space for the return type it does not have and one before the body, with the
    // boundary between them that keeps a line comment out of the body.
    let is_gap = |e: &_| {
        matches!(
            e,
            FormatElement::Space | FormatElement::LineSuffixBoundary { .. }
        )
    };
    let body = ir[..end - 1]
        .iter()
        .rposition(|e| !is_gap(e))
        .map_or(0, |i| i + 1);
    let boundary = (ir[body..end - 1].iter())
        .position(|e| matches!(e, FormatElement::LineSuffixBoundary { .. }))
        .map(|i| ir[body + i].clone());
    let Some(start) = ir
        .iter()
        .position(|e| !matches!(e, FormatElement::Tag(t) if t.is_start()))
    else {
        return false;
    };
    if !(is_token(&ir[start], "function")
        && matches!(ir.get(start + 1), Some(FormatElement::Space)))
    {
        return false;
    }
    ir.drain(body..=end);
    ir.extend(boundary);
    ir.drain(start..start + 2);
    true
}

/// Whether the code `ir` prints starts with a regular expression, not with a comment.
fn starts_with_regex(ir: &[FormatElement<'_>]) -> bool {
    first_printed(ir)
        .is_some_and(|t| t.starts_with('/') && !t.starts_with("/*") && !t.starts_with("//"))
}

/// The first token or text `ir` prints, in its flattest layout.
fn first_printed<'b>(ir: &'b [FormatElement<'_>]) -> Option<&'b str> {
    ir.iter().find_map(|element| match element {
        FormatElement::Token { text } | FormatElement::Text { text, .. }
            if !text.as_str().is_empty() =>
        {
            Some(text.as_str())
        }
        FormatElement::Interned(interned) => first_printed(interned),
        FormatElement::BestFitting(variants) => first_printed(variants.most_flat()),
        _ => None,
    })
}

/// Makes the first soft line after a line comment a hard line, so the comment ends its own line
/// when the soft lines go: left pending, it would flush after the block, into the markup.
fn break_after_line_comments(ir: &mut ArenaVec<'_, FormatElement<'_>>) {
    if !holds_line_comment(ir) {
        return;
    }
    // Interned content is shared, so the lines inside it are rewritten on a copy written in place
    let mut flat = Vec::with_capacity(ir.len());
    flatten_interned(ir, &mut flat);
    let mut in_suffix = false;
    let mut pending = false;
    for element in &mut flat {
        match element {
            FormatElement::Tag(Tag::StartLineSuffix(_)) => in_suffix = true,
            FormatElement::Tag(Tag::EndLineSuffix) => in_suffix = false,
            FormatElement::Text { text, .. } if in_suffix && is_line_comment(text.as_str()) => {
                pending = true;
            }
            FormatElement::Line(LineMode::Soft | LineMode::SoftOrSpace) if pending => {
                *element = FormatElement::Line(LineMode::Hard);
                pending = false;
            }
            FormatElement::Line(_) | FormatElement::LineSuffixBoundary { .. } => pending = false,
            _ => {}
        }
    }
    ir.clear();
    ir.extend(flat);
}

fn is_line_comment(text: &str) -> bool {
    text.starts_with("//")
}

fn holds_line_comment(ir: &[FormatElement<'_>]) -> bool {
    ir.iter().any(|element| match element {
        FormatElement::Text { text, .. } => is_line_comment(text.as_str()),
        FormatElement::Interned(interned) => holds_line_comment(interned),
        _ => false,
    })
}

fn flatten_interned<'a>(ir: &[FormatElement<'a>], flat: &mut Vec<FormatElement<'a>>) {
    for element in ir {
        if let FormatElement::Interned(interned) = element {
            flatten_interned(interned, flat);
        } else {
            flat.push(element.clone());
        }
    }
}

/// The plugin's `trimRight([docs], (d) => d === ';')` on a statement: drops the `;` it ends with.
/// Prettier's doc cleanup merges a `;` into text right before it (`let a;`), and the trim misses
/// that one. `grouped` says that Prettier prints what stands there as a group, though oxc ends it
/// with text.
pub(super) fn trim_semicolon(ir: &mut ArenaVec<'_, FormatElement<'_>>, grouped: bool) {
    let is_text = |e: &FormatElement<'_>| {
        matches!(e, FormatElement::Token { .. } | FormatElement::Text { .. })
    };
    if let Some(i) = last_content(ir)
        && is_token(&ir[i], ";")
        && (grouped || !ir[..i].last().is_some_and(is_text))
    {
        ir.remove(i);
    }
}

fn is_token(element: &FormatElement<'_>, token: &str) -> bool {
    matches!(element, FormatElement::Token { text } if text.as_str() == token)
}

/// The last element that is not a closing tag.
fn last_content(ir: &[FormatElement<'_>]) -> Option<usize> {
    ir.iter()
        .rposition(|e| !matches!(e, FormatElement::Tag(t) if t.is_end()))
}

/// Whether `text`, a script whose TypeScript has errors, parses as TypeScript with JSX, which
/// both of the plugin's script parsers try.
pub(super) fn reads_as_jsx(text: &str) -> bool {
    let allocator = oxc_allocator::Allocator::default();
    // U+0085 and U+200B are whitespace here; whether the plugin's parser throws on them is decided
    // apart.
    let options = oxc_parser::ParseOptions {
        whitespace_beyond_ecmascript: true,
        ..oxc_parser::ParseOptions::default()
    };
    let parsed = oxc_parser::Parser::new(&allocator, text, SourceType::tsx().with_module(true))
        .with_options(options)
        .parse();
    parsed.diagnostics.is_empty() && !parsed.fatal_error
}

/// The errors inside a script's `body`: the TypeScript errors oxc reported for the scripts, and the
/// ones the compiler lets pass.
pub(super) fn script_errors(c: &Component, body: Span) -> impl Iterator<Item = &SyntaxError> {
    let inside = move |error: &&SyntaxError| {
        let at = error.diagnostic.span.start_offset;
        body.start_offset <= at && at <= body.end_offset
    };
    (c.script_typescript_errors.iter())
        .chain(c.javascript.unchecked_errors())
        .filter(inside)
}

#[cfg(test)]
mod tests;
