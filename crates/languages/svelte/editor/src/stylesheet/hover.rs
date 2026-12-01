//! What an editor shows over a component's style sheet, as the official Svelte language server's
//! CSS part shows it.
//!
//! The server reads the sheet with its own parser and shows the hover of the shortest node at the
//! offset: what a rule's selector matches and its specificity, a property's documentation over its
//! declaration, or an at-rule's documentation where the parser reads none of the at-rule.

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::syntax_tree::{
    Combinator, ComplexSelector, Declaration, Rule, RuleKind, Simple,
};

use super::facts;

mod places;
mod preview;
mod specificity;

/// The identifier of the task that writes the hovers at the places the oracle asks at.
pub const TASK: &str = "svelte.css-hover/default";

#[derive(Debug, PartialEq, Eq)]
pub struct Hover {
    pub contents: Contents,
    pub span: Span,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Contents {
    /// Documentation, in markdown where the editor shows it.
    Markup { markdown: bool, value: String },
    /// Strings an editor shows one after another, as the server answers a selector.
    Marked(Vec<Marked>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Marked {
    /// Code in `language`.
    Code {
        language: &'static str,
        value: String,
    },
    /// Markdown, or plain text where the editor shows no markdown.
    Text(String),
}

/// The hover at byte `offset` of `text`, whose style sheet `sheet` is; `markdown` when the editor
/// shows markdown.
#[must_use]
pub fn hover(sheet: &StyleSheet, text: &str, offset: u32, markdown: bool) -> Option<Hover> {
    let search = Search {
        sheet,
        text,
        offset,
        markdown,
    };
    search.rules(&[], &sheet.rules, Body::Statements, &mut Path::default())
}

/// What the server's parser reads in a block.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Body {
    /// The sheet, or the block of an at-rule outside a style rule: rules and at-rules.
    Statements,
    /// The block of an at-rule in a style rule, or of `@scope`: declarations too.
    Nested,
    /// The block of a style rule or of a descriptor at-rule: declarations, rules, and the
    /// at-rules a style rule can hold.
    Declarations,
    /// The block of `@page`, whose at-rules are its margin boxes.
    Page,
}

/// How the server's parser reads an at-rule.
enum AtRule {
    /// As its name alone, which the at-rule's documentation describes, and nothing in it.
    Unknown,
    /// As a node it shows nothing over, with nothing in it read.
    Opaque,
    /// As a block of `body`, which `@media` shows before each selector in it.
    Block { body: Body, media: bool },
}

/// Above the offset: the first selector of each style rule, and the media list of each `@media`.
#[derive(Default)]
struct Path<'s> {
    parents: Vec<&'s ComplexSelector>,
    contexts: Vec<String>,
}

struct Search<'a> {
    sheet: &'a StyleSheet,
    text: &'a str,
    offset: u32,
    markdown: bool,
}

/// What is at the offset in a block.
enum Item<'s> {
    Declaration(&'s Declaration),
    Rule(&'s Rule),
}

impl<'s> Search<'s> {
    fn rules(
        &self,
        declarations: &'s [Declaration],
        rules: &'s [Rule],
        body: Body,
        path: &mut Path<'s>,
    ) -> Option<Hover> {
        let declarations = declarations.iter().map(Item::Declaration);
        let mut found = (declarations.chain(rules.iter().map(Item::Rule)))
            .filter(|item| contains(self.node(item, body), self.offset));
        let first = found.next()?;
        // Of two the offset is between, the shorter node at it, or the later.
        let item = match found.next() {
            Some(second) => {
                let (left, right) = if self.node(&first, body).start_offset
                    < self.node(&second, body).start_offset
                {
                    (first, second)
                } else {
                    (second, first)
                };
                if self.start_length(&right, body) <= end_length(&left) {
                    right
                } else {
                    left
                }
            }
            None => first,
        };
        match item {
            Item::Declaration(declaration) => self.declaration(declaration, body),
            Item::Rule(rule) => self.rule(rule, body, path),
        }
    }

    /// The span of the server's node for `item`, which leaves out a declaration's trailing
    /// comments and the `;` of an at-rule without a block, and holds no more than the name of an
    /// at-rule it does not read.
    fn node(&self, item: &Item<'_>, body: Body) -> Span {
        match item {
            Item::Declaration(declaration) => self.declaration_span(declaration),
            Item::Rule(rule) => match rule.kind {
                RuleKind::At { name, .. }
                    if matches!(at_rule(name.text(self.text), body), AtRule::Unknown) =>
                {
                    Span::new(rule.span.start_offset, name.end_offset)
                }
                RuleKind::At {
                    name,
                    prelude,
                    block: None,
                    ..
                } => {
                    let end = if prelude.is_empty() {
                        name.end_offset
                    } else {
                        without_trailing_comments(prelude, self.sheet).end_offset
                    };
                    Span::new(rule.span.start_offset, end)
                }
                _ => rule.span,
            },
        }
    }

    /// The length of the shortest node of `item` that starts where it does.
    fn start_length(&self, item: &Item<'_>, body: Body) -> u32 {
        match item {
            Item::Declaration(declaration) => declaration.property.len(),
            Item::Rule(rule) => match &rule.kind {
                RuleKind::Style { selectors, .. } => selectors
                    .first()
                    .and_then(|selector| selector.parts.first())
                    .map_or(rule.span.len(), |part| match part.combinator {
                        Some(Combinator::Descendant) | None => part.simple.first().span().len(),
                        Some(Combinator::Column) => 2,
                        Some(_) => 1,
                    }),
                RuleKind::At { name, .. } => match at_rule(name.text(self.text), body) {
                    AtRule::Unknown => name.len() + 1,
                    _ if is_keyframes(name.text(self.text)) => name.len() + 1,
                    _ => rule.span.len(),
                },
                RuleKind::Keyframe { .. } => rule.span.len(),
            },
        }
    }

    fn declaration_span(&self, declaration: &Declaration) -> Span {
        let end = without_trailing_comments(declaration.span, self.sheet);
        Span::new(declaration.span.start_offset, end.end_offset)
    }

    /// The documentation of the declaration's property, over the declaration.
    fn declaration(&self, declaration: &Declaration, body: Body) -> Option<Hover> {
        if body == Body::Statements {
            return None;
        }
        // The server's name of a property leaves out the `_` and `+` that end it.
        let name = declaration.property.text(self.text);
        let entry = facts::property(name.trim_end_matches(['_', '+']))?;
        Some(Hover {
            contents: Contents::Markup {
                markdown: self.markdown,
                value: entry.documentation(self.markdown),
            },
            span: self.declaration_span(declaration),
        })
    }

    fn rule(&self, rule: &'s Rule, body: Body, path: &mut Path<'s>) -> Option<Hover> {
        match &rule.kind {
            RuleKind::Style { selectors, block } => {
                if let Some(selector) = selectors.iter().find(|s| contains(s.span, self.offset)) {
                    // Where the block starts at the selector's end, the shorter node of the two.
                    let at_block = block.start_offset == self.offset
                        && block.len() <= end_of_selector_length(selector, self.text);
                    return (!at_block).then(|| self.selector(selector, path));
                }
                path.parents.push(selectors.first()?);
                let found =
                    self.rules(&rule.declarations, &rule.children, Body::Declarations, path);
                path.parents.pop();
                found
            }
            RuleKind::Keyframe { block, .. } => {
                if !contains(*block, self.offset) {
                    return None;
                }
                self.rules(&rule.declarations, &rule.children, Body::Declarations, path)
            }
            RuleKind::At {
                name,
                prelude,
                block,
                ..
            } => match at_rule(name.text(self.text), body) {
                AtRule::Unknown => {
                    let entry = facts::at_rule(&format!("@{}", name.text(self.text)))?;
                    Some(Hover {
                        contents: Contents::Markup {
                            markdown: self.markdown,
                            value: entry.documentation(self.markdown),
                        },
                        span: Span::new(rule.span.start_offset, name.end_offset),
                    })
                }
                AtRule::Opaque => None,
                AtRule::Block { body, media } => {
                    if !block.is_some_and(|block| contains(block, self.offset)) {
                        return None;
                    }
                    if media {
                        let list = without_comments(*prelude, self.sheet);
                        path.contexts
                            .push(format!("@media {}", list.text(self.text)));
                    }
                    let found = self.rules(&rule.declarations, &rule.children, body, path);
                    if media {
                        path.contexts.pop();
                    }
                    found
                }
            },
        }
    }

    /// The elements `selector` matches, drawn as markup after the media lists above it, and its
    /// specificity.
    fn selector(&self, selector: &ComplexSelector, path: &Path<'_>) -> Hover {
        let mut lines = path.contexts.clone();
        lines.extend(preview::preview(&path.parents, selector, self.text));
        let preview = lines.join("\n");
        let (id, attribute, tag) = specificity::of(selector, self.text);
        let specificity = format!(
            "[Selector Specificity](https://developer.mozilla.org/docs/Web/CSS/Specificity): \
             ({id}, {attribute}, {tag})"
        );
        let preview = if self.markdown {
            Marked::Code {
                language: "html",
                value: preview,
            }
        } else {
            Marked::Text(preview)
        };
        Hover {
            contents: Contents::Marked(vec![preview, Marked::Text(specificity)]),
            span: selector.span,
        }
    }
}

const fn contains(span: Span, offset: u32) -> bool {
    span.start_offset <= offset && offset <= span.end_offset
}

/// The length of the shortest node of `item` that ends where it does: a block's.
fn end_length(item: &Item<'_>) -> u32 {
    match item {
        Item::Declaration(declaration) => declaration.span.len(),
        Item::Rule(rule) => match rule.kind {
            RuleKind::Style { block, .. } | RuleKind::Keyframe { block, .. } => block.len(),
            RuleKind::At { block, .. } => block.map_or(rule.span.len(), Span::len),
        },
    }
}

/// The length of the shortest node that ends where `selector` does: the name in its last simple
/// selector, or the whole simple selector where it ends with a bracket or is no name.
fn end_of_selector_length(selector: &ComplexSelector, text: &str) -> u32 {
    let Some(last) = selector
        .parts
        .last()
        .and_then(|part| part.simple.iter().next_back())
    else {
        return selector.span.len();
    };
    match last {
        Simple::NamespacedType { span, name } if name.text(text) == "*" => span.len(),
        Simple::Class { name, .. } | Simple::NamespacedType { name, .. } => name.len(),
        Simple::PseudoClass { span, name, .. } | Simple::PseudoElement { span, name, .. }
            if span.end_offset == name.end_offset =>
        {
            name.len()
        }
        simple => simple.span().len(),
    }
}

fn is_keyframes(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = ["-webkit-", "-ms-", "-moz-", "-o-"]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .unwrap_or(&name);
    name == "keyframes"
}

/// How the server's parser reads the at-rule `name` in a block it reads as `body`.
fn at_rule(name: &str, body: Body) -> AtRule {
    let lower = name.to_ascii_lowercase();
    // In a style rule's block, and in a block it reads as one, it reads only these.
    let in_rule = matches!(body, Body::Declarations);
    // The block of one of these holds declarations where it is in a style rule.
    let nested = if matches!(body, Body::Declarations | Body::Nested) {
        Body::Nested
    } else {
        Body::Statements
    };
    let block = |body| AtRule::Block { body, media: false };
    match lower.as_str() {
        _ if body == Body::Page => block(Body::Declarations),
        "media" => AtRule::Block {
            body: nested,
            media: true,
        },
        "supports" | "layer" | "container" | "starting-style" => block(nested),
        "scope" => block(Body::Nested),
        _ if in_rule => AtRule::Unknown,
        _ if is_keyframes(&lower) => block(Body::Declarations),
        "font-face" | "viewport" | "-ms-viewport" | "-o-viewport" | "property" => {
            block(Body::Declarations)
        }
        "page" => block(Body::Page),
        "-moz-document" => block(Body::Statements),
        // The server reads `@charset` as no at-rule.
        "import" | "namespace" | "charset" => AtRule::Opaque,
        _ => AtRule::Unknown,
    }
}

#[derive(Debug)]
pub(crate) struct StylesheetHovers;

impl Task for StylesheetHovers {
    fn identifier(&self) -> &'static str {
        TASK
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        // The oracle picks the places from the compiler's tree, so it has none where that fails.
        if let Err(error) = rsvelte_svelte_syntax::fully_parsed(context) {
            out.diagnostics.push(error.clone());
            return;
        }
        let component = match rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript(context) {
            Ok(component) => component,
            Err(error) => return out.diagnostics.push(error.clone()),
        };
        let text = context.source_text();
        match super::of(component, text) {
            Ok(sheet) => {
                let listed = sheet.map_or_else(String::new, |sheet| listed(sheet, text));
                out.file("hover.txt", listed);
            }
            Err(error) => out.diagnostics.push(error),
        }
    }
}

/// Each hover at the places the oracle asks at, a line each. A selector's marked strings are
/// joined as an editor joins them into markdown.
fn listed(sheet: &StyleSheet, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let mut out = String::new();
    for offset in places::places(sheet) {
        let Some(Hover { contents, span }) = hover(sheet, text, offset, true) else {
            continue;
        };
        let (kind, value) = match contents {
            Contents::Markup {
                markdown: true,
                value,
            } => ("markdown", value),
            Contents::Markup {
                markdown: false,
                value,
            } => ("plaintext", value),
            Contents::Marked(items) => {
                let items = items.into_iter().map(|item| match item {
                    Marked::Code { language, value } => format!("```{language}\n{value}\n```"),
                    Marked::Text(value) => value,
                });
                ("marked", items.collect::<Vec<_>>().join("\n\n"))
            }
        };
        crate::hover::line(&mut out, &lines, offset, span, kind, &value);
    }
    out
}

/// `span` to the end of its last token that is not a comment, where the server's node ends.
fn without_trailing_comments(span: Span, sheet: &StyleSheet) -> Span {
    let mut end = span.end_offset;
    let last = sheet.comments.partition_point(|c| c.end_offset <= end);
    for comment in sheet.comments[..last].iter().rev() {
        if comment.end_offset != end || comment.start_offset < span.start_offset {
            break;
        }
        end = comment.start_offset;
        // The whitespace before the comment.
        if let Ok(space) = sheet
            .whitespace
            .binary_search_by_key(&end, |w| w.end_offset)
        {
            end = sheet.whitespace[space].start_offset.max(span.start_offset);
        }
    }
    Span::new(span.start_offset, end)
}

/// `span` without the comments at either end.
fn without_comments(span: Span, sheet: &StyleSheet) -> Span {
    without_trailing_comments(super::without_leading_comments(span, sheet), sheet)
}

#[cfg(test)]
mod tests;
