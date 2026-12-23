use oxc_ast::ast::{BindingPattern, Expression};
use rsvelte_document_printer::write::{self, Container};
use rsvelte_typescript_tree::{ExpressionIdentifier, PatternIdentifier};

use super::whitespace::{ends_with_linebreak, only_ws, starts_with_linebreak};
use super::{Line, Printer, R, Span, TemplateNode, TemplateNodeIdentifier, Unsupported, nothing};

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockWs {
    None,
    Space,
    Line,
}

impl Printer<'_, '_, '_> {
    pub(super) fn if_block(&mut self, identifier: TemplateNodeIdentifier) -> R<()> {
        let TemplateNode::If {
            test, consequent, ..
        } = *self.c.node(identifier)
        else {
            unreachable!("an if block")
        };
        write::open(&mut self.out, Container::Group);
        self.block_tag("{#if ", test)?;
        let c = self.c;
        self.block_children(c.children(consequent))?;
        self.if_alternate(identifier)?;
        self.block_end("{/if}");
        Ok(())
    }

    pub(super) fn each_block(&mut self, identifier: TemplateNodeIdentifier) -> R<()> {
        let TemplateNode::Each {
            expression,
            context,
            index,
            key,
            body,
            fallback,
            has_fallback,
            ..
        } = *self.c.node(identifier)
        else {
            unreachable!("an each block")
        };
        // Svelte reads `{#each a as b}` as a context even when TypeScript could read `a as b`;
        // this parser does not yet when `a` ends in a bracket.
        if context.is_none()
            && matches!(
                self.c.javascript.get_expression(expression),
                Expression::TSAsExpression(_)
            )
        {
            return Err(Unsupported::at(
                "an `{#each}` context the parser read as a TypeScript cast",
                self.javascript_span(expression),
            ));
        }
        let e = self.expression(expression, true, false)?;
        write::open(&mut self.out, Container::Group);
        write::lit(&mut self.out, "{#each ");
        self.out.write_element(e);
        // `{#each items}` and `{#each items, i}` have no context.
        if context.is_some() {
            let context = self.expand(context)?;
            write::text_parts(&mut self.out, [" as", &context]);
        }
        if let Some(index) = index {
            let BindingPattern::BindingIdentifier(index) =
                &self.c.javascript.get_pattern(index).pattern
            else {
                unreachable!("an index is a name")
            };
            write::text_parts(&mut self.out, [", ", index.name.as_str()]);
        }
        if let Some(key) = key {
            let key = self.expression(key, true, false)?;
            write::lit(&mut self.out, " (");
            self.out.write_element(key);
            write::lit(&mut self.out, ")");
        }
        write::lit(&mut self.out, "}");
        let c = self.c;
        self.block_children(c.children(body))?;
        if has_fallback {
            #[expect(
                clippy::literal_string_with_formatting_args,
                reason = "Svelte's `{:else}` tag"
            )]
            write::lit(&mut self.out, "{:else}");
            self.block_children(c.children(fallback))?;
        }
        self.block_end("{/each}");
        Ok(())
    }

    pub(super) fn key_block(&mut self, identifier: TemplateNodeIdentifier) -> R<()> {
        let TemplateNode::Key {
            expression, body, ..
        } = *self.c.node(identifier)
        else {
            unreachable!("a key block")
        };
        write::open(&mut self.out, Container::Group);
        self.block_tag("{#key ", expression)?;
        let c = self.c;
        self.block_children(c.children(body))?;
        self.block_end("{/key}");
        Ok(())
    }

    /// A block's opening tag of `expression`.
    fn block_tag(&mut self, open: &'static str, expression: ExpressionIdentifier) -> R<()> {
        let e = self.expression(expression, true, false)?;
        write::lit(&mut self.out, open);
        self.out.write_element(e);
        write::lit(&mut self.out, "}");
        Ok(())
    }

    /// A block's closing tag, which breaks the block's group.
    fn block_end(&mut self, close: &'static str) {
        write::lit(&mut self.out, close);
        write::break_parent(&mut self.out);
        write::close(&mut self.out, Container::Group);
    }

    pub(super) fn await_block(&mut self, identifier: TemplateNodeIdentifier) -> R<()> {
        let TemplateNode::Await {
            expression,
            value,
            error,
            pending,
            then,
            catch,
            ..
        } = *self.c.node(identifier)
        else {
            unreachable!("an await block")
        };
        let c = self.c;
        let branch = |r: rsvelte_svelte_syntax::syntax_tree::Range| {
            r.present().map_or(&[][..], |r| c.children(r))
        };
        // An empty `{:catch}` stays: without one, Svelte rethrows the rejection.
        let has_catch = catch.present().is_some();
        let (pending, then, catch) = (branch(pending), branch(then), branch(catch));
        let has = |p: &Self, children: &[TemplateNodeIdentifier]| {
            children.iter().any(|&n| !p.is_empty_text(n))
        };
        let (has_pending, has_then) = (has(self, pending), has(self, then));
        let e = self.expression(expression, true, false)?;
        write::open(&mut self.out, Container::Group);
        if !has_pending && (has_then || has_catch) {
            let (word, pattern, children) = if has_then {
                (" then", value, then)
            } else {
                (" catch", error, catch)
            };
            let pattern = self.expand(pattern)?;
            write::open(&mut self.out, Container::Group);
            write::lit(&mut self.out, "{#await ");
            self.out.write_element(e);
            write::text_parts(&mut self.out, [word, &pattern, "}"]);
            write::close(&mut self.out, Container::Group);
            self.block_children(children)?;
        } else {
            write::open(&mut self.out, Container::Group);
            write::lit(&mut self.out, "{#await ");
            self.out.write_element(e);
            write::lit(&mut self.out, "}");
            write::close(&mut self.out, Container::Group);
            if has_pending {
                self.block_children(pending)?;
            }
            if has_then {
                self.branch_tag("{:then", value)?;
                self.block_children(then)?;
            }
        }
        if (has_pending || has_then) && has_catch {
            self.branch_tag("{:catch", error)?;
            self.block_children(catch)?;
        }
        write::lit(&mut self.out, "{/await}");
        write::close(&mut self.out, Container::Group);
        Ok(())
    }

    /// `{:then …}` or `{:catch …}` of `pattern`, in a group of its own.
    fn branch_tag(&mut self, open: &'static str, pattern: Option<PatternIdentifier>) -> R<()> {
        let pattern = self.expand(pattern)?;
        write::open(&mut self.out, Container::Group);
        write::text_parts(&mut self.out, [open, &pattern, "}"]);
        write::close(&mut self.out, Container::Group);
        Ok(())
    }

    pub(super) fn snippet_block(&mut self, identifier: TemplateNodeIdentifier) -> R<()> {
        let TemplateNode::Snippet {
            name,
            parameters,
            body,
            span,
            ..
        } = *self.c.node(identifier)
        else {
            unreachable!("a snippet block")
        };
        self.refuse_unembedded(span)?;
        let c = self.c;
        // From the name to the `)`, the text the plugin formats as `function name(…) {}`.
        let name_start = self.javascript_span(name).start_offset;
        // The parameters' span holds their parentheses.
        let head_end = c.javascript.get_parameters(parameters).span.end;
        let signature = self.snippet_signature(Span::new(name_start, head_end))?;
        write::lit(&mut self.out, "{#snippet ");
        self.out.write_element(signature);
        write::lit(&mut self.out, "}");
        self.block_children(c.children(body))?;
        write::lit(&mut self.out, "{/snippet}");
        Ok(())
    }

    /// `printIfBlockAlternate`.
    fn if_alternate(&mut self, identifier: TemplateNodeIdentifier) -> R<()> {
        let TemplateNode::If { alternate, .. } = *self.c.node(identifier) else {
            unreachable!("an if block")
        };
        let Some(alternate) = alternate else {
            return Ok(());
        };
        let c = self.c;
        let children = c.children(alternate);
        if let [only] = children
            && let TemplateNode::If {
                test,
                consequent,
                elseif: true,
                ..
            } = *self.c.node(*only)
        {
            self.block_tag("{:else if ", test)?;
            self.block_children(c.children(consequent))?;
            return self.if_alternate(*only);
        }
        #[expect(
            clippy::literal_string_with_formatting_args,
            reason = "Svelte's `{:else}` tag"
        )]
        write::lit(&mut self.out, "{:else}");
        self.block_children(children)
    }

    /// `printSvelteBlockChildren`.
    fn block_children(&mut self, children: &[TemplateNodeIdentifier]) -> R<()> {
        if children.is_empty() {
            return Ok(());
        }
        let start = self.block_ws(children, true);
        let end = self.block_ws(children, false);
        let any_line = start == BlockWs::Line || end == BlockWs::Line;
        let line = |ws: BlockWs| -> Line {
            match ws {
                BlockWs::None => nothing,
                _ if any_line => write::hardline,
                _ => write::line,
            }
        };
        let (startline, endline) = (line(start), line(end));
        let first = children[0];
        let last = *children.last().expect("non-empty");
        if self.text_starts_ws(first) {
            self.trim_left(first);
        }
        if self.text_ends_ws(last) {
            self.trim_right(last);
        }
        write::open(&mut self.out, Container::Indent);
        startline(&mut self.out);
        write::open(&mut self.out, Container::Group);
        self.print_children(children)?;
        write::close(&mut self.out, Container::Group);
        write::close(&mut self.out, Container::Indent);
        endline(&mut self.out);
        Ok(())
    }

    /// `checkWhitespaceAtStartOfSvelteBlock` / `…AtEndOfSvelteBlock`.
    fn block_ws(&self, children: &[TemplateNodeIdentifier], start: bool) -> BlockWs {
        let edge = if start {
            children[0]
        } else {
            *children.last().expect("non-empty")
        };
        if start {
            if self.text_starts_linebreak(edge) {
                return BlockWs::Line;
            }
            if self.text_starts_ws(edge) {
                return BlockWs::Space;
            }
            // The Svelte parser may swallow whitespace between the block's `}` and its first child.
            let start_offset = self.c.node(edge).span().start_offset as usize;
            let bytes = self.source_text.as_bytes();
            if let Some(brace) = bytes[..(start_offset + 1).min(bytes.len())]
                .iter()
                .rposition(|&b| b == b'}')
                && brace > 0
                && start_offset > brace + 1
            {
                let between = &self.source_text[brace + 1..start_offset];
                if only_ws(between) {
                    return if starts_with_linebreak(between, 1) {
                        BlockWs::Line
                    } else {
                        BlockWs::Space
                    };
                }
            }
        } else {
            if self.text_ends_linebreak(edge, 1) {
                return BlockWs::Line;
            }
            if self.text_ends_ws(edge) {
                return BlockWs::Space;
            }
            let end_offset = self.c.node(edge).span().end_offset as usize;
            if let Some(offset) = self.source_text[end_offset..].find('{') {
                let brace = end_offset + offset;
                if brace > 0 && end_offset < brace {
                    let between = &self.source_text[end_offset..brace];
                    if only_ws(between) {
                        return if ends_with_linebreak(between, 1) {
                            BlockWs::Line
                        } else {
                            BlockWs::Space
                        };
                    }
                }
            }
        }
        BlockWs::None
    }
}
