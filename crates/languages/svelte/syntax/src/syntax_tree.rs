//! The Svelte surface tree.
//!
//! Template nodes live in flat vectors and refer to each other by index;
//! every JavaScript part (scripts and template) lives in the one oxc [`Tree`] of the
//! component, with spans in the component's text.

pub use element_end::{ClosingTag, ElementEnd, ImplicitlyClosed};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::performance::buffer_pool;
use rsvelte_kernel::source::positions::Span;
use rsvelte_kernel::source::tokens::{TokenKind, Tokens};
pub use rsvelte_markup_syntax::{decode_attribute, decode_text, escape_markup};
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_typescript_tree::{
    DeclarationIdentifier, ExpressionIdentifier, Holes, ParametersIdentifier, PatternIdentifier,
    ProgramIdentifier, SyntaxError, Tree, TypeParametersIdentifier,
};

use crate::parse::split_words;

pub type TemplateNodeIdentifier = u32;

/// A slice of one of the side vectors (`children`, `attributes`, `parts`, `modifiers`,
/// `debug_identifiers`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Range {
    pub start: u32,
    pub len: u32,
}

impl Range {
    /// An absent child list, which is not the empty one: `{#await p}{:then}{/await}` has an empty
    /// `then` and no `catch`.
    pub(crate) const ABSENT: Self = Self {
        start: u32::MAX,
        len: 0,
    };

    /// The items of `list` from `start` to its end.
    pub(crate) const fn since<T>(list: &[T], start: usize) -> Self {
        Self {
            start: start as u32,
            len: (list.len() - start) as u32,
        }
    }

    pub fn get<T>(self, v: &[T]) -> &[T] {
        &v[self.start as usize..(self.start + self.len) as usize]
    }

    #[must_use]
    pub const fn present(self) -> Option<Self> {
        if self.start == u32::MAX {
            None
        } else {
            Some(self)
        }
    }
}

#[derive(Debug)]
pub enum TemplateNode {
    Text {
        span: Span,
    },
    Comment {
        span: Span,
        data: Span,
    },
    Expression {
        expression: ExpressionIdentifier,
        span: Span,
    },
    Element {
        name: Span,
        /// What a component's name (`Foo`, `ui.Button`) refers to.
        component: Option<ExpressionIdentifier>,
        attributes: Range,
        children: Range,
        /// `<name …>` (or `<name … />`).
        start_tag: Span,
        /// Written `<name … />`.
        self_closing: bool,
        /// Upstream's `RegularElement`: not a component, a `svelte:` element, a `<title>` in
        /// `<svelte:head>` or a `<slot>` outside a shadow root's template.
        regular: bool,
        end: ElementEnd,
        span: Span,
    },
    If {
        test: ExpressionIdentifier,
        consequent: Range,
        /// An `{:else if}` branch is an alternate holding one `If` with `elseif` set.
        alternate: Option<Range>,
        elseif: bool,
        span: Span,
    },
    /// `{#each expression as context, index (key)}…{:else}…{/each}`
    Each {
        expression: ExpressionIdentifier,
        /// The pattern after `as`.
        context: Option<PatternIdentifier>,
        /// A binding identifier, so scope analysis can declare it.
        index: Option<PatternIdentifier>,
        key: Option<ExpressionIdentifier>,
        body: Range,
        /// Meaningful only with `has_fallback`: `{:else}` with nothing after it is an empty
        /// fallback, not an absent one.
        fallback: Range,
        has_fallback: bool,
        span: Span,
    },
    /// `{#key expression}…{/key}`
    Key {
        expression: ExpressionIdentifier,
        body: Range,
        span: Span,
    },
    /// `{#await expression}…{:then value}…{:catch error}…{/await}`. `{#await p then v}` has no
    /// pending branch. An absent branch is `Range::ABSENT`.
    Await {
        expression: ExpressionIdentifier,
        value: Option<PatternIdentifier>,
        error: Option<PatternIdentifier>,
        pending: Range,
        then: Range,
        catch: Range,
        span: Span,
    },
    /// `{#snippet name(parameters)}…{/snippet}`
    Snippet {
        /// An identifier reference.
        name: ExpressionIdentifier,
        /// `<T>` after the name, as written; only in TypeScript.
        type_parameters: Option<Span>,
        /// The type parameters of `type_parameters`, when they parse.
        generics: Option<TypeParametersIdentifier>,
        parameters: ParametersIdentifier,
        body: Range,
        span: Span,
    },
    /// `{@render expression}`, where the expression is a call or an optional call.
    Render {
        expression: ExpressionIdentifier,
        span: Span,
    },
    /// `{@html expression}`
    Html {
        expression: ExpressionIdentifier,
        span: Span,
    },
    /// `{@const pattern = expression}`, as the `const` declaration it stands for.
    Const {
        declaration: DeclarationIdentifier,
        span: Span,
    },
    /// `{@debug a, b}`; the identifiers are in [`Component::debug_identifiers`].
    Debug {
        identifiers: Range,
        /// Right after `debug`, where the official parser starts to read the identifiers.
        read: u32,
        span: Span,
    },
    /// `{let …}` or `{const …}`: a variable declaration in the template.
    Declaration {
        declaration: DeclarationIdentifier,
        span: Span,
    },
}

impl TemplateNode {
    #[must_use]
    pub const fn span(&self) -> Span {
        match *self {
            Self::Text { span }
            | Self::Comment { span, .. }
            | Self::Expression { span, .. }
            | Self::Element { span, .. }
            | Self::If { span, .. }
            | Self::Each { span, .. }
            | Self::Key { span, .. }
            | Self::Await { span, .. }
            | Self::Snippet { span, .. }
            | Self::Render { span, .. }
            | Self::Html { span, .. }
            | Self::Const { span, .. }
            | Self::Debug { span, .. }
            | Self::Declaration { span, .. } => span,
        }
    }
}

#[derive(Debug)]
pub struct Attribute {
    pub kind: AttributeKind,
    /// As written: `bind:value` for a binding, `on:click|once` for an event directive, empty for
    /// an `{@attach}` or a spread.
    pub name: Span,
    /// A directive's `|modifier` names, in [`Component::modifiers`].
    pub modifiers: Range,
    /// What the name of a `use:`, `transition:`, `in:`, `out:` or `animate:` directive refers to:
    /// an identifier or a member chain (`a.b`); absent for other attributes.
    pub target: Option<ExpressionIdentifier>,
    pub value: AttributeValue,
    pub span: Span,
    /// `a="…"` rather than `a={…}`; upstream keeps the two apart and a few rules differ.
    pub quoted: bool,
    /// Written `{a}` rather than `a={a}`, or `bind:a` rather than `bind:a={a}`.
    pub shorthand: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributeKind {
    Attribute,
    /// `bind:name={expression}`; the value is the one expression.
    Bind,
    /// `{@attach expression}`; the name is empty and the value is the one expression.
    Attach,
    /// `class:name={expression}`; the value is the one expression.
    Class,
    /// `{...expression}`; the name is empty and the value is the one expression.
    Spread,
    /// `on:name={handler}`; without a value the event is forwarded.
    On,
    /// `use:action={argument}`
    Use,
    /// `transition:name`, `in:name` or `out:name`, with the directions it runs in.
    Transition {
        intro: bool,
        outro: bool,
    },
    /// `animate:name={parameters}`
    Animate,
    /// `style:property={value}`, or text and expressions like an attribute's value.
    Style,
    /// `let:name={pattern}`
    Let,
}

impl AttributeKind {
    /// The length of the prefix before the directive's name, the `:` included.
    #[must_use]
    pub(crate) const fn prefix_len(self) -> Option<u32> {
        Some(match self {
            Self::Bind => "bind:".len() as u32,
            Self::Class => "class:".len() as u32,
            Self::On => "on:".len() as u32,
            Self::Use => "use:".len() as u32,
            Self::Transition {
                intro: true,
                outro: true,
            } => "transition:".len() as u32,
            Self::Transition { intro: true, .. } => "in:".len() as u32,
            Self::Transition { .. } => "out:".len() as u32,
            Self::Animate => "animate:".len() as u32,
            Self::Style => "style:".len() as u32,
            Self::Let => "let:".len() as u32,
            Self::Attribute | Self::Attach | Self::Spread => return None,
        })
    }
}

impl Attribute {
    /// The name after a directive's prefix and before its modifiers: `value` in `bind:value`,
    /// `click` in `on:click|once`.
    #[must_use]
    pub fn directive_name(&self, modifiers: &[Span]) -> Option<Span> {
        let prefix = self.kind.prefix_len()?;
        // The modifier's span starts after its `|`.
        let end_offset = self
            .modifiers
            .get(modifiers)
            .first()
            .map_or(self.name.end_offset, |first| first.start_offset - 1);
        Some(Span::new(self.name.start_offset + prefix, end_offset))
    }
}

#[derive(Debug, Clone, Copy)]
pub enum AttributeValue {
    /// `<input disabled>`
    True,
    /// Text and `{expression}` chunks; `{x}` and the shorthand `{x}` are one chunk.
    Parts(Range),
}

/// A chunk of an attribute value as written.
#[derive(Debug, Clone, Copy)]
pub enum Part {
    Text(Span),
    Expression {
        expression: ExpressionIdentifier,
        /// Braces included.
        span: Span,
    },
}

mod each_assertion;
mod element_end;
mod tag_attribute;
pub use each_assertion::EachAssertion;
pub use tag_attribute::{TagAttributes, tag_attribute_end};

#[derive(Debug)]
pub struct Script {
    pub span: Span,
    pub attributes: Vec<TagAttributes>,
    pub content: Span,
    pub program: ProgramIdentifier,
    /// Whether its program is TypeScript: the component's `lang="ts"`, a script
    /// [`crate::parse::parse_reading_scripts_as_typescript`] read as TypeScript, or any script
    /// [`crate::parse::parse_for_formatter`] read.
    pub typescript: bool,
    /// The type parameters of an instance script's `generics="…"`, when they parse.
    pub generics: Option<TypeParametersIdentifier>,
    /// The text of a script read as TSX that no statement of its program reads.
    pub holes: Holes,
}

#[derive(Debug)]
pub struct Style {
    pub span: Span,
    pub attributes: Vec<TagAttributes>,
    /// The text between the tags.
    pub content: Span,
    /// The CSS parser's error stays here, so a tool that does not read the style sheet still
    /// gets the component, as `svelte-eslint-parser` does. In
    /// [`crate::parse::parse_for_formatter`]'s reading it is the empty sheet Svelte reads once
    /// Prettier's plugin has taken the content out, unless no `</style>` closes it.
    pub sheet: Result<StyleSheet, Diagnostic>,
}

impl Style {
    /// Where upstream raises the sheet's error: as it reads the `<style>` element, before it goes
    /// on to the rest of the document.
    #[must_use]
    pub const fn raised_at(&self) -> u32 {
        self.span.start_offset
    }
}

impl Component {
    /// The style sheet's parse error, which the compiler reports as the component's.
    #[must_use]
    pub fn style_error(&self) -> Option<&Diagnostic> {
        self.style.as_ref()?.sheet.as_ref().err()
    }

    /// `<script module>`, then `<script>`, whichever exist.
    pub fn scripts(&self) -> impl Iterator<Item = &Script> {
        self.module.iter().chain(&self.instance)
    }
}

#[derive(Debug)]
pub struct Component {
    pub javascript: Tree,
    /// Whether the template's code was read as TypeScript.
    pub typescript: bool,
    pub nodes: Vec<TemplateNode>,
    pub children: Vec<TemplateNodeIdentifier>,
    pub attributes: Vec<Attribute>,
    pub parts: Vec<Part>,
    /// The `|modifier` names of directives.
    pub modifiers: Vec<Span>,
    /// The identifiers of `{@debug}` tags.
    pub debug_identifiers: Vec<ExpressionIdentifier>,
    /// The `//` and `/* */` comments between the attributes of tags, in order.
    pub tag_comments: Vec<Span>,
    /// In the order the parser closed them, inner elements first.
    pub implicitly_closed: Vec<ImplicitlyClosed>,
    /// The elements and blocks the component ends inside, innermost first, which only the loose
    /// parser reads.
    pub left_open: Vec<TemplateNodeIdentifier>,
    /// In the order of their expressions.
    pub each_assertions: Vec<EachAssertion>,
    pub root: Range,
    /// `<script module>`, whose program is in the same [`Tree`].
    pub module: Option<Script>,
    pub instance: Option<Script>,
    pub style: Option<Style>,
    /// Read by [`crate::parse::parse_reading_scripts_as_typescript`], the errors of each script
    /// the compiler rejects that TypeScript rejects too, in order; read by
    /// [`crate::parse::parse_as_checked`], those its language rejects. Empty otherwise.
    pub script_typescript_errors: Vec<SyntaxError>,
    /// The whole document as tokens: markup, the JavaScript parser's tokens and comments, and the
    /// whitespace between them. The style sheet is one [`TokenType::Stylesheet`] token. Read by
    /// [`crate::parse::parse`] and [`crate::parse::parse_loose`], a text is one token, which
    /// [`Self::words`] splits. Read by [`crate::parse::parse_for_formatter`], a text and a script
    /// are one token each, and a component without JavaScript comments outside its scripts has no
    /// tokens.
    pub tokens: Tokens<TokenType>,
}

/// A token of a component. Punctuation is split the way the parser reads it: `{#if`, `{:else`
/// and `{/if` are one [`TokenType::BlockOpen`] each, the `}` that ends them a
/// [`TokenType::MustacheClose`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenType {
    /// A word of text; the whitespace between words is [`TokenType::Whitespace`]. Read by
    /// [`crate::parse::parse`], [`crate::parse::parse_loose`] and
    /// [`crate::parse::parse_for_formatter`], the whole text.
    Text,
    MarkupComment,
    /// `<`
    TagOpen,
    /// `</`
    EndTagOpen,
    TagName,
    /// `>`
    TagEnd,
    /// `/>`
    SelfClose,
    AttributeName,
    /// `=`
    Eq,
    /// `"`
    DoubleQuote,
    /// `'`
    SingleQuote,
    /// A word of an attribute value's text, or the whole text as [`TokenType::Text`].
    AttributeText,
    /// `{`
    MustacheOpen,
    /// `}`
    MustacheClose,
    BlockOpen,
    /// `if` in `{:else if`, `as` in `{#each … as …}`, `@attach` in `{@attach …}`.
    BlockKeyword,
    JavaScript(oxc_parser::Kind),
    JavaScriptComment,
    Whitespace,
    /// A style sheet's content, until the CSS parser records its own tokens.
    Stylesheet,
    /// A snippet's type parameter list, `<T>`, which Svelte skips without reading it.
    TypeParameters,
    /// A script's content, for a reader that takes its tokens and comments from its program.
    Script,
    /// A leading U+FEFF, which belongs to no node.
    ByteOrderMark,
}

impl TokenKind for TokenType {
    fn is_trivia(self) -> bool {
        matches!(self, Self::Whitespace | Self::JavaScriptComment)
    }
}

/// The template's columns go back to the thread's [`buffer_pool`] for the next document, as the
/// script's do.
impl Drop for Component {
    fn drop(&mut self) {
        buffer_pool::give_keyed::<Self, _>(std::mem::take(&mut self.nodes));
        buffer_pool::give_keyed::<Self, _>(std::mem::take(&mut self.children));
        buffer_pool::give_keyed::<Self, _>(std::mem::take(&mut self.attributes));
        buffer_pool::give_keyed::<Self, _>(std::mem::take(&mut self.parts));
        buffer_pool::give_keyed::<Self, _>(std::mem::take(&mut self.modifiers));
        buffer_pool::give_keyed::<Self, _>(std::mem::take(&mut self.debug_identifiers));
    }
}

impl Component {
    /// [`Self::tokens`] with each text split into words and the whitespace between them, as a
    /// reader that asks which word starts a line wants it. Read by [`crate::parse::parse`] and
    /// [`crate::parse::parse_loose`], a text is one token; the other readings split it already.
    #[must_use]
    pub fn words(&self, source_text: &str) -> Tokens<TokenType> {
        let mut words = Tokens::with_capacity(self.tokens.len());
        for token in self.tokens.iter() {
            if matches!(token.kind, TokenType::Text | TokenType::AttributeText) {
                let text = token.span.text(source_text);
                split_words(text, token.span.start_offset, token.kind, &mut words);
            } else {
                words.push(token.kind, token.span);
            }
        }
        words
    }

    /// Whether svelte2tsx reads the component as TypeScript, and svelte-check's checker its
    /// output: either script's `lang`, or its `type` without one, names TypeScript. The
    /// compiler's rule, which reads the whole text, differs.
    #[must_use]
    pub fn checked_as_typescript(&self, source: &str) -> bool {
        [&self.instance, &self.module]
            .into_iter()
            .flatten()
            .any(|script| {
                rsvelte_markup_syntax::script_language::checked_as_typescript(|name| {
                    (script.attributes.iter())
                        .find(|(at, _)| at.text(source) == name)
                        .map(|(_, value)| value.map_or("", |value| value.text(source)))
                })
            })
    }

    #[must_use]
    pub fn node(&self, identifier: TemplateNodeIdentifier) -> &TemplateNode {
        &self.nodes[identifier as usize]
    }

    #[must_use]
    pub fn children(&self, r: Range) -> &[TemplateNodeIdentifier] {
        r.get(&self.children)
    }

    /// `{#if a}…{:else if b}…{:else}…{/if}` as the `If` nodes `[a, b]`: an `{:else if}` is an `If`
    /// that is the only child of the previous one's `alternate`.
    #[must_use]
    pub fn if_branches(&self, identifier: TemplateNodeIdentifier) -> Vec<TemplateNodeIdentifier> {
        let mut branches = vec![identifier];
        let mut last = identifier;
        while let TemplateNode::If {
            alternate: Some(a), ..
        } = self.node(last)
        {
            match self.children(*a) {
                [only] if matches!(self.node(*only), TemplateNode::If { elseif: true, .. }) => {
                    branches.push(*only);
                    last = *only;
                }
                _ => break,
            }
        }
        branches
    }

    #[must_use]
    pub fn attributes(&self, r: Range) -> &[Attribute] {
        r.get(&self.attributes)
    }

    /// The attributes and children of `<svelte:options>`, which the parser allows only once and
    /// only among the root's children.
    #[must_use]
    pub fn svelte_options(
        &self,
        source: &str,
    ) -> Option<(&[Attribute], &[TemplateNodeIdentifier])> {
        self.children(self.root)
            .iter()
            .find_map(|&node| match *self.node(node) {
                TemplateNode::Element {
                    name,
                    attributes,
                    children,
                    ..
                } if name.text(source) == "svelte:options" => {
                    Some((self.attributes(attributes), self.children(children)))
                }
                _ => None,
            })
    }

    /// The attribute `name` of `<svelte:options>`.
    #[must_use]
    pub fn svelte_option(&self, source: &str, name: &str) -> Option<&Attribute> {
        let (attributes, _) = self.svelte_options(source)?;
        attributes.iter().find(|a| a.name.text(source) == name)
    }

    /// The value of the boolean option `name` of `<svelte:options>`, which the parser has
    /// checked is bare or a boolean literal.
    #[must_use]
    pub fn svelte_option_flag(&self, source: &str, name: &str) -> Option<bool> {
        let attribute = self.svelte_option(source, name)?;
        Some(match attribute.value {
            AttributeValue::True => true,
            AttributeValue::Parts(parts) => !matches!(
                self.parts(parts),
                [Part::Expression { expression, .. }]
                    if matches!(
                        self.javascript.get_expression(*expression).without_parentheses(),
                        oxc_ast::ast::Expression::BooleanLiteral(b) if !b.value
                    )
            ),
        })
    }

    #[must_use]
    pub fn parts(&self, r: Range) -> &[Part] {
        r.get(&self.parts)
    }

    #[must_use]
    pub fn modifiers(&self, r: Range) -> &[Span] {
        r.get(&self.modifiers)
    }

    #[must_use]
    pub fn debug_identifiers(&self, r: Range) -> &[ExpressionIdentifier] {
        r.get(&self.debug_identifiers)
    }
}

// Pinned so a change to the surface tree's layout is a decision.
const _: () = assert!(
    size_of::<TemplateNode>() == 48,
    "`TemplateNode` is 48 bytes"
);
const _: () = assert!(size_of::<Attribute>() == 44, "`Attribute` is 44 bytes");
