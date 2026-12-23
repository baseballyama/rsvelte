//! A document's layout written straight into `oxc_formatter_core`'s elements, in Prettier's doc
//! vocabulary ([`mod@write`]), together with the layouts oxc's own formatters build for the
//! languages embedded in it ([`Embedding`]), and printed by oxc's printer.

mod embedding;
pub mod write;

pub use embedding::{DocumentContext, Embedding};
