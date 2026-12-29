//! Blocks and the nodes of a fragment.

use oxc_ast::ast::{BindingPattern, TSTypeAnnotation, VariableDeclaration};
use oxc_span::GetSpan;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::{TemplateNode, decode_attribute, decode_text};

use super::estree::TypedPattern;
use super::{Place, Printer};

impl Printer<'_> {
    /// A block: `{#if}`, `{#key}` or `{#await}`.
    pub(super) fn template_block(&mut self, id: u32, node: &TemplateNode, place: Place) {
        match *node {
            TemplateNode::If {
                test,
                consequent,
                alternate,
                elseif,
                span,
            } => {
                // svelte starts an `{:else if}` block at its brace.
                let span = if elseif {
                    let brace = self.source[..span.start_offset as usize].rfind('{');
                    Span::new(
                        brace.map_or(span.start_offset, |at| at as u32),
                        span.end_offset,
                    )
                } else {
                    span
                };
                self.template_tag("IfBlock", id, span, |p| {
                    p.out.key("elseif").boolean(elseif);
                    p.out.key("test");
                    p.expression(test);
                    p.out.key("consequent");
                    p.range(consequent, place);
                    p.out.key("alternate");
                    match alternate {
                        Some(alternate) => p.range(alternate, place),
                        None => p.out.null(),
                    }
                });
            }
            TemplateNode::Key {
                expression,
                body,
                span,
            } => {
                self.template_tag("KeyBlock", id, span, |p| {
                    p.out.key("expression");
                    p.expression(expression);
                    p.out.key("fragment");
                    p.range(body, place);
                });
            }
            TemplateNode::Await {
                expression,
                value,
                error,
                pending,
                then,
                catch,
                span,
            } => {
                self.template_tag("AwaitBlock", id, span, |p| {
                    p.out.key("expression");
                    p.expression(expression);
                    for (key, pattern) in [("value", value), ("error", error)] {
                        p.out.key(key);
                        match pattern {
                            Some(pattern) => {
                                let pattern = p.component.javascript.get_pattern(pattern);
                                p.read_pattern(
                                    &pattern.pattern,
                                    pattern.type_annotation.as_deref(),
                                );
                            }
                            None => p.out.null(),
                        }
                    }
                    for (key, range) in [("pending", pending), ("then", then), ("catch", catch)] {
                        p.out.key(key);
                        p.optional_range(range, place);
                    }
                });
            }
            _ => unreachable!("node() passes blocks only"),
        }
    }

    pub(super) fn snippet_block(&mut self, id: u32, node: &TemplateNode, place: Place) {
        let TemplateNode::Snippet {
            name,
            type_parameters,
            parameters,
            body,
            span,
            ..
        } = *node
        else {
            unreachable!("node() passes snippets only");
        };
        self.template_tag("SnippetBlock", id, span, |p| {
            p.out.key("expression");
            let name = p.component.javascript.get_expression(name);
            let name = rsvelte_typescript_tree::node_span(name);
            p.identifier(name, None);
            p.out.key("parameters").array();
            let parameters = p.component.javascript.get_parameters(parameters);
            // svelte reads them all from the `(` as one function's, which it drops.
            let read = parameters.span.start;
            p.enclosed(parameters.span, Some(read), |p, read| {
                for parameter in &parameters.items {
                    p.javascript_read(parameter, Some(read));
                }
                if let Some(rest) = &parameters.rest {
                    p.javascript_read(&**rest, Some(read));
                }
            });
            p.out.end();
            if let Some(type_parameters) = type_parameters {
                // svelte keeps the text between the angle brackets.
                let text = type_parameters.text(p.source);
                let inner = text.strip_prefix('<').and_then(|t| t.strip_suffix('>'));
                p.out.key("typeParams").string(inner.unwrap_or(text));
            }
            p.out.key("body");
            p.range(body, place);
        });
    }

    pub(super) fn each_block(&mut self, id: u32, node: &TemplateNode, place: Place) {
        let TemplateNode::Each {
            expression,
            context,
            index,
            key,
            body,
            fallback,
            has_fallback,
            span,
        } = *node
        else {
            unreachable!("node() passes each blocks only");
        };
        self.template_tag("EachBlock", id, span, |p| {
            p.out.key("expression");
            let tree = p.component.javascript.get_expression(expression);
            let assertions = &p.component.each_assertions;
            let stretch = (assertions.binary_search_by_key(&expression, |a| a.expression))
                .ok()
                .map(|at| {
                    let assertion = assertions[at];
                    let span = tree.span();
                    super::estree::Stretch {
                        root: span.start,
                        from: span.end,
                        operand: assertion.operand,
                        to: assertion.end,
                    }
                });
            // Without an `as` of its own, svelte reads the index as the end of a sequence.
            let sequence = (index.filter(|_| context.is_none() || stretch.is_some()))
                .map(|index| p.component.javascript.get_pattern(index).span.end);
            p.out.stretch(stretch);
            match sequence {
                Some(end) => {
                    let start = p.out.with_parentheses(tree.span(), 0).start;
                    let sequence = oxc_span::Span::new(start, end);
                    p.enclosed(sequence, None, |p, read| {
                        p.read_expression(tree, Some(read), 0);
                    });
                }
                None => p.read_expression(tree, None, 0),
            }
            p.out.stretch(None);
            p.out.key("body");
            p.range(body, place);
            p.out.key("context");
            match context {
                Some(context) => {
                    let pattern = p.component.javascript.get_pattern(context);
                    p.read_pattern(&pattern.pattern, pattern.type_annotation.as_deref());
                }
                None => p.out.null(),
            }
            if let Some(index) = index {
                let pattern = p.component.javascript.get_pattern(index);
                let name = Span::new(pattern.span.start, pattern.span.end);
                p.out.key("index").string(name.text(p.source));
            }
            if let Some(key) = key {
                p.out.key("key");
                let key = p.component.javascript.get_expression(key);
                p.read_expression(key, None, 1);
            }
            if has_fallback {
                p.out.key("fallback");
                p.range(fallback, place);
            }
        });
    }

    pub(super) fn node(&mut self, id: u32, place: Place) {
        let component = self.component;
        match component.node(id) {
            &TemplateNode::Text { span } => {
                self.out.object();
                self.out.key("type").kind("Text");
                self.span(span);
                let raw = self.text(span);
                self.out.key("raw").string(raw);
                let data = if place.in_textarea {
                    decode_attribute(raw)
                } else {
                    decode_text(raw)
                };
                self.out.key("data").string(&data);
                self.out.end();
            }
            &TemplateNode::Comment { span, data } => {
                self.out.object();
                self.out.key("type").kind("Comment");
                self.span(span);
                self.out.key("data").string(data.text(self.source));
                self.out.end();
            }
            &TemplateNode::Expression { expression, span } => {
                self.tag("ExpressionTag", span, |p| {
                    p.out.key("expression");
                    p.expression(expression);
                });
            }
            &TemplateNode::Html { expression, span } => {
                self.tag("HtmlTag", span, |p| {
                    p.out.key("expression");
                    p.expression(expression);
                });
            }
            &TemplateNode::Render { expression, span } => {
                self.tag("RenderTag", span, |p| {
                    p.out.key("expression");
                    p.expression(expression);
                });
            }
            &TemplateNode::Const { declaration, span } => {
                self.tag("ConstTag", span, |p| {
                    p.out.key("declaration");
                    p.const_declaration(declaration, span);
                });
            }
            &TemplateNode::Declaration { declaration, span } => {
                self.tag("DeclarationTag", span, |p| {
                    p.out.key("declaration");
                    let declaration = p.component.javascript.get_declaration(declaration);
                    if is_unread(declaration) {
                        p.unread_declaration(declaration);
                    } else {
                        p.javascript(declaration);
                    }
                });
            }
            &TemplateNode::Debug {
                identifiers,
                read,
                span,
            } => {
                self.tag("DebugTag", span, |p| {
                    p.out.key("identifiers").array();
                    let identifiers = p.component.debug_identifiers(identifiers);
                    let write = |p: &mut Self, read| {
                        for &identifier in identifiers {
                            let identifier = p.component.javascript.get_expression(identifier);
                            p.read_expression(identifier, Some(read), 0);
                        }
                    };
                    // svelte reads two or more as one sequence, then keeps its expressions.
                    match (identifiers.first(), identifiers.last()) {
                        (Some(&first), Some(&last)) if identifiers.len() > 1 => {
                            let span = |identifier| {
                                let expression = p.component.javascript.get_expression(identifier);
                                p.out.with_parentheses(expression.span(), 0)
                            };
                            let sequence = oxc_span::Span::new(span(first).start, span(last).end);
                            p.enclosed(sequence, Some(read), write);
                        }
                        _ => write(p, read),
                    }
                    p.out.end();
                });
            }
            node @ TemplateNode::Each { .. } => self.each_block(id, node, place),
            node @ (TemplateNode::If { .. }
            | TemplateNode::Key { .. }
            | TemplateNode::Await { .. }) => self.template_block(id, node, place),
            node @ TemplateNode::Snippet { .. } => self.snippet_block(id, node, place),
            &TemplateNode::Element {
                name,
                attributes,
                children,
                span,
                ..
            } => self.element(id, name, attributes, children, span, place),
        }
    }

    /// The declaration the loose parser makes of one that does not parse, which svelte writes
    /// without a `loc`.
    fn unread_declaration(&mut self, declaration: &VariableDeclaration<'_>) {
        let at = |p: &mut Self, span: oxc_span::Span| {
            p.span(Span::new(span.start, span.end));
        };
        self.out.object();
        self.out.key("type").kind("VariableDeclaration");
        self.out.key("kind").string(declaration.kind.as_str());
        self.out.key("declarations").array();
        for declarator in &declaration.declarations {
            self.out.object();
            self.out.key("type").kind("VariableDeclarator");
            self.out.key("id").object();
            self.out.key("type").kind("Identifier");
            self.out.key("name").string("");
            at(self, declarator.id.span());
            self.out.end();
            self.out.key("init").null();
            at(self, declarator.span);
            self.out.end();
        }
        self.out.end();
        at(self, declaration.span);
        self.out.end();
    }

    /// An identifier that svelte's parser reads itself, with a `loc` from its locator.
    pub(super) fn identifier(&mut self, span: Span, annotation: Option<&TSTypeAnnotation<'_>>) {
        self.out.object();
        self.out.key("type").kind("Identifier");
        self.out.key("name").string(span.text(self.source));
        self.span(span);
        let (start, end) = (
            self.lines.line_column(span.start_offset),
            self.lines.line_column(span.end_offset),
        );
        self.out.key("loc").places(&start, &end, true);
        if let Some(annotation) = annotation {
            self.out.key("typeAnnotation").object();
            self.out.key("type").kind("TSTypeAnnotation");
            self.span(Span::new(span.end_offset, annotation.span.end));
            self.out.key("typeAnnotation");
            self.javascript(&annotation.type_annotation);
            self.out.end();
        }
        self.out.end();
    }

    /// A pattern as svelte's `read_pattern` reads it: an identifier itself, a destructuring
    /// pattern through acorn, and then its type.
    pub(super) fn read_pattern(
        &mut self,
        pattern: &BindingPattern<'_>,
        annotation: Option<&TSTypeAnnotation<'_>>,
    ) {
        match (pattern, annotation) {
            (BindingPattern::BindingIdentifier(id), _) => {
                self.identifier(Span::new(id.span.start, id.span.end), annotation);
            }
            (_, Some(annotation)) => {
                let pattern = TypedPattern {
                    pattern,
                    annotation,
                };
                let reading = self.reading(pattern.span(), None, None);
                self.out.typed_pattern(&pattern, reading);
            }
            (_, None) => self.javascript(pattern),
        }
    }

    /// `{@const id = init}`'s declaration, which svelte builds around the pattern and the
    /// expression it reads.
    pub(super) fn const_declaration(
        &mut self,
        declaration: rsvelte_typescript_tree::DeclarationIdentifier,
        tag: Span,
    ) {
        let declaration = self.component.javascript.get_declaration(declaration);
        let Some(declarator) = declaration.declarations.first() else {
            self.out.null();
            return;
        };
        let close = tag.end_offset - 1;
        self.out.object();
        self.out.key("type").kind("VariableDeclaration");
        self.out.key("kind").string("const");
        self.out.key("declarations").array().object();
        self.out.key("type").kind("VariableDeclarator");
        self.out.key("id");
        self.read_pattern(&declarator.id, declarator.type_annotation.as_deref());
        self.out.key("init");
        match &declarator.init {
            Some(init) => self.read_expression(init, None, 0),
            None => self.out.null(),
        }
        let end = (declarator.init.as_ref()).map_or(declarator.span.end, |init| {
            self.out.with_parentheses(init.span(), 0).end
        });
        self.span(Span::new(declarator.span.start, end));
        self.out.end().end();
        self.span(Span::new(tag.start_offset + 2, close));
        self.out.end();
    }
}

/// Whether `declaration` is the loose parser's for one that does not parse: its declarator has no
/// name, which a declaration that parses cannot have.
fn is_unread(declaration: &VariableDeclaration<'_>) -> bool {
    matches!(&declaration.declarations[..], [declarator]
        if declarator.id.get_binding_identifier().is_some_and(|id| id.name.is_empty()))
}
