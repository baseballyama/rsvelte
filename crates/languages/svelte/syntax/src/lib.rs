//! Svelte source trees and their parser.

pub mod markup_scanner;
pub mod names;
pub mod parse;
pub mod svelte_diagnostics;
pub mod syntax_tree;

mod computation;
pub use computation::{
    PLUGIN, Parsed, ParsedAsChecked, ParsedAsTypeScript, fully_parsed, matches, parsed_for_editor,
    parsed_reading_scripts_as_typescript, register,
};
