//! CSS trees and their parser.
//!
//! Positions are absolute offsets into the document that embeds the style sheet, so an embedding
//! language never translates coordinates.

pub use parser::{ParseError, nth_of_selectors, parse, parse_for_lint, parse_until};
pub use syntax_tree::StyleSheet;

pub mod language_service;
pub(crate) mod parser;
pub mod postcss;
pub mod properties;
pub mod syntax_tree;
