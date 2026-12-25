//! `vscode-css-languageservice` 6.3.10's parser, which the official Svelte language server's CSS
//! features read a style sheet with, and its parse errors.

mod parser;
pub mod scanner;
pub mod tree;

pub use parser::parse;
