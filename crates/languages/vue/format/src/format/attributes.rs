use oxc_span::GetSpan;
use rsvelte_document_printer::write::{self, Container};
use rsvelte_kernel::diagnostics::Unsupported;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::document_span;
use rsvelte_vue_syntax::syntax_tree::{Attribute, AttributeKind, DirectiveExpression};

use super::{Attributes, NodeIdentifier, NodeKind, Printer, R};

impl Printer<'_, '_, '_> {
    /// `printAttributes`.
    pub(super) fn attributes(&mut self, i: NodeIdentifier) -> R<()> {
        let NodeKind::Element { attributes, .. } = self.node(i).kind else {
            unreachable!("an element")
        };
        let self_closing = self.node(i).self_closing;
        let count = match attributes {
            Attributes::Template(list) => list.len(),
            Attributes::Block(list) => list.len(),
        };
        if count == 0 {
            if self_closing {
                write::lit(&mut self.out, " ");
            }
            return Ok(());
        }
        write::open(&mut self.out, Container::Indent);
        match attributes {
            Attributes::Template(list) => {
                for a in list {
                    write::line(&mut self.out);
                    self.attribute(a)?;
                }
            }
            Attributes::Block(list) => {
                for &(name, value) in list {
                    write::line(&mut self.out);
                    self.plain_attribute(name.text(self.source_text), value)?;
                }
            }
        }
        write::close(&mut self.out, Container::Indent);
        let parent = self.tree.parent(i);
        let hug_end = self
            .first(i)
            .is_some_and(|f| self.borrows_parent_open_end(f))
            || (self_closing && self.borrows_last_child_close_end(parent));
        match (hug_end, self_closing) {
            (true, true) => write::lit(&mut self.out, " "),
            (true, false) => {}
            (false, true) => write::line(&mut self.out),
            (false, false) => write::softline(&mut self.out),
        }
        Ok(())
    }

    /// The generic `attribute` print: the value with its preferred quote.
    pub(super) fn plain_attribute(&mut self, name: &str, value: Option<Span>) -> R<()> {
        let Some(v) = value else {
            write::text(&mut self.out, name);
            return Ok(());
        };
        let raw = v.text(self.source_text);
        if raw.contains(['\n', '\r']) {
            return Err(Unsupported::at("a multi-line attribute value", v));
        }
        let value = raw.replace("&apos;", "'").replace("&quot;", "\"");
        let (quote, escaped) = if value.matches('"').count() > value.matches('\'').count() {
            ("'", value.replace('\'', "&apos;"))
        } else {
            ("\"", value.replace('"', "&quot;"))
        };
        write::text_parts(&mut self.out, [name, "=", quote, &escaped, quote]);
        Ok(())
    }

    /// A template attribute: prettier's embedded attribute printers, then the generic one.
    pub(super) fn attribute(&mut self, a: &Attribute) -> R<()> {
        let name = a.name.text(self.source_text);
        let Some(v) = a.value else {
            write::text(&mut self.out, name);
            return Ok(());
        };
        let raw = v.text(self.source_text);
        match &a.kind {
            AttributeKind::Static => {
                let lower = name.to_ascii_lowercase();
                if lower.starts_with("on")
                    || matches!(lower.as_str(), "style" | "srcset" | "sizes" | "allow")
                {
                    return Err(Unsupported::at(
                        "an attribute prettier formats as code",
                        a.span,
                    ));
                }
                if name == "class" && !raw.contains("{{") {
                    let value = raw.replace("&apos;", "'").replace("&quot;", "\"");
                    let collapsed: Vec<&str> = value.split_ascii_whitespace().collect();
                    let value = collapsed.join(" ").replace('"', "&quot;");
                    write::text_parts(&mut self.out, [name, "=\"", &value, "\""]);
                    return Ok(());
                }
                self.plain_attribute(name, a.value)
            }
            AttributeKind::Directive(d) => {
                if raw.contains(['&', '"']) {
                    return Err(Unsupported::at("an entity or quote in a directive", v));
                }
                match &d.exp {
                    DirectiveExpression::None => {
                        write::text(&mut self.out, name);
                        Ok(())
                    }
                    DirectiveExpression::Expression(_) => {
                        let value = self.directive_value(d.name, v)?;
                        self.directive(name, |p| {
                            p.out.write_element(value);
                            Ok(())
                        })
                    }
                    DirectiveExpression::For(f) => {
                        let source = self.component.javascript.get_expression(f.source).span();
                        self.directive(name, |p| p.v_for(v, f.parameters, document_span(source)))
                    }
                }
            }
        }
    }

    /// `name="value"`, with what `value` writes in a group.
    fn directive(&mut self, name: &str, value: impl FnOnce(&mut Self) -> R<()>) -> R<()> {
        write::text_parts(&mut self.out, [name, "=\""]);
        write::open(&mut self.out, Container::Group);
        value(self)?;
        write::close(&mut self.out, Container::Group);
        write::lit(&mut self.out, "\"");
        Ok(())
    }
}
