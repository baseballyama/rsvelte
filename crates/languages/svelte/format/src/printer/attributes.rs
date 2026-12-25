use oxc_formatter_core::FormatElement;
use rsvelte_document_printer::write::{self, Container};

use super::expressions::Comments;
use super::{
    Attribute, AttributeKind, AttributeValue, Cow, ElementKind, Part, Printer, R, Span,
    Unsupported, literal_lines,
};

/// The plugin's whitespace normalization of a `class` attribute's text on a regular element.
fn normalize_class(raw: &str, is_last_part: bool) -> String {
    // `([^ \t\n])(([ \t]+$)|([ \t]+(\r?\n))|[ \t]+)` → collapse inner runs, drop them before a
    // line break, keep them at the very end.
    let b = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let run_start = i + 1;
        if !matches!(c, b' ' | b'\t' | b'\n')
            && run_start < b.len()
            && matches!(b[run_start], b' ' | b'\t')
        {
            let mut j = run_start;
            while j < b.len() && matches!(b[j], b' ' | b'\t') {
                j += 1;
            }
            out.push_str(&raw[i..run_start]);
            if j == b.len() {
                out.push_str(&raw[run_start..j]);
            } else if b[j] == b'\n' {
                out.push('\n');
                j += 1;
            } else {
                out.push(' ');
            }
            i = j;
            continue;
        }
        let ch = raw[i..].chars().next().expect("in bounds");
        out.push(ch);
        i += ch.len_utf8();
    }
    // `([^ \t\n])[ \t]+$` → `$1` at the end of the value, `$1 ` before an expression.
    let trimmed = out.trim_end_matches([' ', '\t']);
    if trimmed.len() < out.len() && !trimmed.is_empty() && !trimmed.ends_with('\n') {
        let mut s = trimmed.to_owned();
        if !is_last_part {
            s.push(' ');
        }
        return s;
    }
    out
}

/// A value's text as written, made safe for the double quotes the printer puts around every quoted
/// value: Svelte reads `&quot;` in a value as `"`.
pub(super) fn in_double_quotes(raw: &str) -> Cow<'_, str> {
    if raw.contains('"') {
        Cow::Owned(raw.replace('"', "&quot;"))
    } else {
        Cow::Borrowed(raw)
    }
}

impl<'x> Printer<'_, '_, 'x> {
    /// The plugin's `print` for an attribute, a spread, an attachment or a directive.
    pub(super) fn attribute(&mut self, a: &Attribute, element: ElementKind) -> R<()> {
        let (comp, source_text) = (self.c, self.source_text);
        // As written: the directive's prefix, its name and, where kept, its `|modifiers`. The
        // plugin keeps them only on `on:`, `transition:`, `in:`, `out:` and `style:`, and Svelte
        // ignores them on the others.
        let keeps_modifiers = matches!(
            a.kind,
            AttributeKind::On | AttributeKind::Transition { .. } | AttributeKind::Style
        );
        let name = match a.directive_name(&comp.modifiers) {
            Some(n) if !keeps_modifiers => {
                Span::new(a.name.start_offset, n.end_offset).text(source_text)
            }
            _ => a.name.text(source_text),
        };
        let parts = match a.value {
            AttributeValue::True => &[][..],
            AttributeValue::Parts(r) => r.get(&comp.parts),
        };
        let lone = match parts {
            [Part::Expression { expression, .. }] => Some(*expression),
            _ => None,
        };
        let shorthand = self.options.svelte_allow_shorthand;
        let directive = a
            .directive_name(&comp.modifiers)
            .map(|n| n.text(source_text));
        // `value={value}`: an identifier named like the attribute or directive, without a type.
        let named_like = |n: &str| {
            lone.is_some_and(|e| {
                matches!(comp.javascript.get_expression(e),
                    oxc_ast::ast::Expression::Identifier(identifier) if identifier.name == n)
            })
        };
        match a.kind {
            AttributeKind::Attach | AttributeKind::Spread => {
                let expression = lone.expect("an attachment or a spread is one expression");
                let e = self.expression(expression, false, false)?;
                write::lit(
                    &mut self.out,
                    if a.kind == AttributeKind::Attach {
                        "{@attach "
                    } else {
                        "{..."
                    },
                );
                self.out.write_element(e);
                write::lit(&mut self.out, "}");
            }
            AttributeKind::Attribute => {
                if named_like(name) {
                    self.shorthand_or_expanded(shorthand, name);
                } else if parts.is_empty() {
                    write::text(&mut self.out, name);
                } else {
                    self.named_value(name, parts, element, false)?;
                }
            }
            AttributeKind::Style => {
                let property = directive.expect("a style directive has a name");
                if parts.is_empty() || named_like(property) {
                    if shorthand {
                        write::text(&mut self.out, name);
                    } else {
                        write::text_parts(&mut self.out, [name, "={", property, "}"]);
                    }
                } else {
                    self.named_value(name, parts, element, true)?;
                }
            }
            AttributeKind::Bind | AttributeKind::Class => {
                let property = directive.expect("a directive has a name");
                self.binding(a, name, lone, shorthand && named_like(property))?;
            }
            AttributeKind::Let => {
                let property = directive.expect("a let directive has a name");
                if parts.is_empty() || named_like(property) {
                    write::text(&mut self.out, name);
                } else {
                    self.directive_value(a, name, lone)?;
                }
            }
            AttributeKind::Use
            | AttributeKind::Animate
            | AttributeKind::On
            | AttributeKind::Transition { .. } => self.directive_value(a, name, lone)?,
        }
        Ok(())
    }

    /// A `bind:` or `class:` directive, written as its name alone when `short`.
    fn binding(
        &mut self,
        a: &Attribute,
        name: &str,
        lone: Option<rsvelte_typescript_tree::ExpressionIdentifier>,
        short: bool,
    ) -> R<()> {
        // `class:foo-bar` alone: Svelte makes an identifier of the whole name.
        let written_short = lone.is_some_and(|e| {
            let s = self.javascript_span(e);
            a.name.start_offset <= s.start_offset && s.end_offset <= a.name.end_offset
        });
        if short || (self.options.svelte_allow_shorthand && written_short) {
            write::text(&mut self.out, name);
            return Ok(());
        }
        let expression = lone.expect("a binding or class directive has one expression");
        let bind = a.kind == AttributeKind::Bind;
        let e = self.expression_with(expression, false, false, bind, Comments::AsThePlugin)?;
        // `surroundWithSoftline` belongs to `embed`, which "off" skips.
        let embedded = self.options.embedded_language_formatting
            != crate::options::EmbeddedLanguageFormatting::Off;
        write::text_parts(&mut self.out, [name, "={"]);
        if bind && embedded {
            self.surround_with_softline(e);
        } else {
            self.out.write_element(e);
        }
        write::lit(&mut self.out, "}");
        Ok(())
    }

    /// `{name}` or, without `svelteAllowShorthand`, `name={name}`.
    fn shorthand_or_expanded(&mut self, shorthand: bool, name: &str) {
        if shorthand {
            write::text_parts(&mut self.out, ["{", name, "}"]);
        } else {
            write::text_parts(&mut self.out, [name, "={", name, "}"]);
        }
    }

    /// `name` and, with a value, `={expression}`.
    fn directive_value(
        &mut self,
        a: &Attribute,
        name: &str,
        lone: Option<rsvelte_typescript_tree::ExpressionIdentifier>,
    ) -> R<()> {
        if matches!(a.value, AttributeValue::True) {
            write::text(&mut self.out, name);
            return Ok(());
        }
        let Some(expression) = lone else {
            return Err(Unsupported::at(
                "a directive whose value is not one expression",
                a.span,
            ));
        };
        let e = self.expression(expression, false, false)?;
        write::text(&mut self.out, name);
        write::lit(&mut self.out, "={");
        self.out.write_element(e);
        write::lit(&mut self.out, "}");
        Ok(())
    }

    /// `printJS`'s `surroundWithSoftline`: a long binding breaks inside its braces.
    fn surround_with_softline(&mut self, e: FormatElement<'x>) {
        let f = &mut self.out;
        // `group([indent([softline, group(e), dedent(softline)])])` without the dedent, which
        // would leave the group no flat summary.
        write::open(f, Container::Group);
        write::open(f, Container::Indent);
        write::softline(f);
        write::open(f, Container::Group);
        f.write_element(e);
        write::close(f, Container::Group);
        write::close(f, Container::Indent);
        write::softline(f);
        write::close(f, Container::Group);
    }

    /// `name=value`: a lone expression unquoted, anything else in double quotes. The text of an
    /// attribute prints as written but for its `"` (the plugin counts it as pre-formatted); a style
    /// directive's text is not, so its words are filled like the template's.
    fn named_value(
        &mut self,
        name: &str,
        parts: &[Part],
        element: ElementKind,
        fill_text: bool,
    ) -> R<()> {
        let source_text = self.source_text;
        let lone = matches!(parts, [Part::Expression { .. }]);
        write::text(&mut self.out, name);
        write::lit(&mut self.out, if lone { "=" } else { "=\"" });
        let count = parts.len();
        for (i, p) in parts.iter().enumerate() {
            match *p {
                Part::Text(span) => {
                    let raw = in_double_quotes(span.text(source_text));
                    // Inside `<pre>` the plugin prints a style directive's text as written.
                    if fill_text && self.in_pre {
                        if raw.contains('\n') {
                            return Err(Unsupported::at(
                                "a style directive's text over several lines in <pre>",
                                span,
                            ));
                        }
                        write::text(&mut self.out, &raw);
                    } else if fill_text {
                        self.whitespace_or_words(&raw);
                    } else if name == "class" && element == ElementKind::Regular {
                        literal_lines(&mut self.out, &normalize_class(&raw, i + 1 == count));
                    } else {
                        literal_lines(&mut self.out, &raw);
                    }
                }
                Part::Expression { expression, .. } => {
                    let e = self.expression(expression, false, !lone)?;
                    write::lit(&mut self.out, "{");
                    self.out.write_element(e);
                    write::lit(&mut self.out, "}");
                }
            }
        }
        if !lone {
            write::lit(&mut self.out, "\"");
        }
        Ok(())
    }
}
