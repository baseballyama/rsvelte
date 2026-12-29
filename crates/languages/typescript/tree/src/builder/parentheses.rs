//! The parentheses around a sequence, which upstream asks for in an attribute's or a `bind:`
//! value.

use oxc_parser::ParseOptions;

impl super::TreeBuilder<'_> {
    /// Records that the source wrapped the node at `span` in `pairs` pairs of parentheses, which
    /// the tree drops.
    pub fn record_parentheses(&mut self, span: oxc_span::Span, pairs: u8) {
        // Sorted once, when the trees are finished.
        self.parentheses.push((span, pairs));
    }
}

/// `ESTree` has no parentheses, and the formatter requires that they are not kept. Regular
/// expressions are validated, as acorn validates them.
pub(super) fn options() -> ParseOptions {
    ParseOptions {
        preserve_parens: false,
        parse_regular_expression: true,
        // The host's parser decides about U+0085 and U+200B, from the irregular whitespace.
        whitespace_beyond_ecmascript: true,
        ..ParseOptions::default()
    }
}
