//! How the parser reads a component, as each reader asks.

/// The markup the parser accepts beyond the compiler's.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Markup {
    Compiler,
    /// A self-closing `<script …/>` or `<style …/>` at the root, read as a plain element.
    SelfClosingBlocks,
    /// What upstream's loose parser accepts.
    Loose,
    /// The loose parser's markup, and past what it refuses while a tag is typed.
    Editor,
}

/// How the parser reads each script's content.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scripts {
    /// As the compiler does.
    Read,
    /// Not at all: each program is empty.
    Left,
    /// As the compiler does, and as TypeScript where the compiler rejects it.
    ReadAsTypeScript,
    /// As Prettier's Svelte plugin reads it: as TypeScript, which its `babel-ts` reads, and with
    /// none of it given to acorn, since the plugin takes each script's content out before Svelte
    /// parses the component.
    ReadAsPrettier,
    /// As [`super::parse_as_checked`] does.
    ReadAsChecked,
}

/// How the parser records a text's tokens: a reader asks for what it reads, and the tree is the
/// same either way.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TextTokens {
    /// Each word and the whitespace between words, as lint asks which word starts a line.
    Words,
    /// The whole text as one token of its kind.
    Whole,
}
