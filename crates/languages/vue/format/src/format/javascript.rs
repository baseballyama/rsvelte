//! The component's JavaScript, formatted by `oxc_formatter` from its source text in the root oxc's
//! own Vue formatter gives each part, as Prettier formats each part from its text.

use oxc_formatter::{
    ExpressionLayout, ExpressionRoot, HostSequence, JsEmbeddedIn, JsRoot, ParamsParens,
    ProgramLayout, ProgramSemicolons, QuoteStyle,
};
use oxc_formatter_core::{FormatElement, normalize_newlines};
use oxc_span::SourceType;
use rsvelte_document_printer::{Embedding, write};
use rsvelte_kernel::diagnostics::Unsupported;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::ParametersIdentifier;
use rsvelte_vue_syntax::syntax_tree::DirectiveName;

use super::{Printer, R};

const fn expression(layout: ExpressionLayout) -> ExpressionRoot {
    ExpressionRoot {
        layout,
        tailwind_classes: false,
        ends_at_double_brace: false,
        reads_as_statements: false,
        sequence: HostSequence::Code,
        regex_start_in_parens: false,
        without_parent: false,
        in_jsx_braces: false,
        host_suffix: 0,
    }
}

impl<'x> Printer<'_, '_, 'x> {
    /// The source in `span`, formatted as `root`.
    fn javascript(
        &self,
        span: Span,
        root: JsRoot,
        embedded_in: JsEmbeddedIn,
    ) -> R<FormatElement<'x>> {
        self.try_javascript(span, root, embedded_in)
            .ok_or_else(|| Unsupported::at("code that oxc's formatter does not format", span))
    }

    fn try_javascript(
        &self,
        span: Span,
        root: JsRoot,
        embedded_in: JsEmbeddedIn,
    ) -> Option<FormatElement<'x>> {
        let text = normalize_newlines(span.text(self.source_text));
        // Prettier reads a script without `lang="ts"` with `babel`, which reads JSX.
        let source_type = if self.component.typescript {
            SourceType::ts()
        } else {
            SourceType::mjs().with_jsx(true)
        };
        let ir = oxc_formatter::format_to_ir(
            self.embedding.session(),
            &text,
            source_type,
            self.options.clone(),
            root,
            embedded_in,
            None,
        )
        .ok()?;
        Some(Embedding::kept(ir.ir))
    }

    /// A `<style>` body, as `textToDoc` returns it (no trailing line).
    pub(super) fn style(&mut self, content: Span) -> R<FormatElement<'x>> {
        let text = content.text(self.source_text);
        if text.trim_ascii().is_empty() {
            return Ok(write::layout(&mut self.out, |_| {}));
        }
        // The sheet's IR borrows its text, so it goes into the session's arena.
        let text = self
            .embedding
            .session()
            .allocator()
            .alloc_str(&normalize_newlines(text));
        let core = super::core_options();
        let options = oxc_formatter_css::CssFormatOptions {
            indent_style: core.indent_style,
            indent_width: core.indent_width,
            line_width: core.line_width,
            line_ending: core.line_ending,
            ..oxc_formatter_css::CssFormatOptions::default()
        };
        #[expect(
            clippy::map_err_ignore,
            reason = "oxc's diagnostic points into the sheet, not the component"
        )]
        let ir = oxc_formatter_css::format_to_ir(self.embedding.session(), text, options, None)
            .map_err(|_| Unsupported::at("CSS that oxc's formatter does not format", content))?;
        Ok(Embedding::kept(ir.ir))
    }

    /// A `<script setup>` body, as `textToDoc` returns it (no trailing line).
    pub(super) fn script(&self, content: Span) -> R<FormatElement<'x>> {
        let root = JsRoot::Program {
            semicolons: ProgramSemicolons::AsOptions,
            layout: ProgramLayout::Bare,
        };
        self.javascript(content, root, JsEmbeddedIn::default())
    }

    /// The code of `{{ … }}` at `span`, trimmed as Vue compiles it.
    pub(super) fn interpolation(&self, span: Span) -> R<FormatElement<'x>> {
        let inner = Span::new(span.start_offset + 2, span.end_offset - 2);
        let text = inner.text(self.source_text);
        let start = inner.start_offset + (text.len() - text.trim_ascii_start().len()) as u32;
        let end = inner.end_offset - (text.len() - text.trim_ascii_end().len()) as u32;
        let root = JsRoot::Expression(ExpressionRoot {
            ends_at_double_brace: true,
            ..expression(ExpressionLayout::Bare)
        });
        let embedded_in = JsEmbeddedIn {
            inlines_code: true,
            template_expressions_only: false,
            ..JsEmbeddedIn::default()
        };
        self.javascript(Span::new(start, end), root, embedded_in)
    }

    /// A directive's value at `value`, as oxc's Vue formatter reads a directive of its name.
    pub(super) fn directive_value(&self, name: DirectiveName, value: Span) -> R<FormatElement<'x>> {
        let embedded_in = JsEmbeddedIn {
            html_attribute_quote: Some(QuoteStyle::Double),
            inlines_code: true,
            template_expressions_only: false,
            ..JsEmbeddedIn::default()
        };
        let root = match name {
            DirectiveName::Bind => {
                JsRoot::Expression(expression(ExpressionLayout::Hug { literals: true }))
            }
            DirectiveName::On => {
                let handler = JsRoot::Expression(ExpressionRoot {
                    reads_as_statements: true,
                    // `$event => (…)`
                    sequence: HostSequence::InHostParens,
                    ..expression(ExpressionLayout::Hug { literals: false })
                });
                if let Some(d) = self.try_javascript(value, handler, embedded_in) {
                    return Ok(d);
                }
                JsRoot::Program {
                    semicolons: ProgramSemicolons::MarksStatements,
                    layout: ProgramLayout::Indented,
                }
            }
            DirectiveName::If | DirectiveName::ElseIf => JsRoot::Expression(ExpressionRoot {
                sequence: HostSequence::InHostParens,
                ..expression(ExpressionLayout::Hug { literals: false })
            }),
            DirectiveName::Else | DirectiveName::For | DirectiveName::Model => {
                JsRoot::Expression(expression(ExpressionLayout::Hug { literals: false }))
            }
        };
        self.javascript(value, root, embedded_in)
    }

    /// `printVueVForDirective`: the aliases as the parameters Vue splits, then the source.
    pub(super) fn v_for(
        &mut self,
        value: Span,
        parameters: ParametersIdentifier,
        source: Span,
    ) -> R<()> {
        let embedded_in = JsEmbeddedIn {
            html_attribute_quote: Some(QuoteStyle::Double),
            inlines_code: true,
            template_expressions_only: false,
            ..JsEmbeddedIn::default()
        };
        let parameters = self.component.javascript.get_parameters(parameters);
        let first = parameters.items.first().map(|p| p.span.start);
        let last = parameters
            .rest
            .as_ref()
            .map(|r| r.span.end)
            .or_else(|| parameters.items.last().map(|p| p.span.end));
        let (Some(first), Some(last)) = (first, last) else {
            return Err(Unsupported::at("a v-for without an alias", value));
        };
        let left = self.javascript(
            Span::new(first, last),
            JsRoot::FunctionParams {
                parens: ParamsParens::WhenMany,
            },
            embedded_in,
        )?;
        let between = Span::new(last, source.start_offset).text(self.source_text);
        let op = if between.trim_end().ends_with("of") {
            "of"
        } else {
            "in"
        };
        let right = self.javascript(
            source,
            JsRoot::Expression(expression(ExpressionLayout::Group)),
            embedded_in,
        )?;
        self.out.write_element(left);
        write::text_parts(&mut self.out, [" ", op, " "]);
        self.out.write_element(right);
        Ok(())
    }
}
