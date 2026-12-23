//! How an element ended, and the tag that closed one implicitly.

use rsvelte_kernel::source::positions::Span;

use super::TemplateNodeIdentifier;

/// What ended an element, as the parser read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementEnd {
    /// Its start tag: written `<name … />`, a void element, or, for the loose parser, a start
    /// tag that does not close.
    StartTag,
    /// Its own `</name>`, the last tokens of the element.
    EndTag,
    /// The start tag of the next sibling, an element it cannot hold.
    NextStartTag,
    /// The end tag of an ancestor: an element's, or, for the loose parser, a block's `{/…}`.
    AncestorEndTag,
    /// Nothing: the component ends inside it, which only the loose parser reads.
    LeftOpen,
}

/// An element closed by another element's tag, which upstream's parser warns about as
/// `element_implicitly_closed` when it closes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImplicitlyClosed {
    pub element: TemplateNodeIdentifier,
    pub by: ClosingTag,
}

/// The tag that closed an element implicitly, by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClosingTag {
    /// `<name`, of the next sibling.
    Start(Span),
    /// `</name`, of an ancestor.
    End(Span),
}

impl ElementEnd {
    /// Whether the element's own `</name>` ends it.
    #[must_use]
    pub const fn has_end_tag(self) -> bool {
        matches!(self, Self::EndTag)
    }
}
