//! Svelte compilation tasks.

pub(crate) mod computation;
pub(crate) mod input;
pub mod lower;
pub mod render_plan;
pub mod stylesheet;
pub mod svelte_config;

mod compiler;
mod configuration;
mod extension;
mod identity;
mod module;
mod outcome;
mod parse;
mod rejection;
mod task;
mod warnings;

pub use compiler::{
    AskHash, CompileOptions, CompileResult, ComponentSets, JavaScript, ModuleCompileOptions,
    Stylesheet, UNKNOWN_FILENAME, VERSION, compile, compile_module, injects_stylesheet,
};
pub use computation::{Identified, Planned, ScopedStylesheet, compile_errors, register_validation};
pub use configuration::{
    Configuration, CssHash, CssHashInput, StylesheetDecision, StylesheetPlacement,
};
pub use extension::EXTENSION;
pub use identity::OutputIdentity;
pub use input::{CompileInput, Development, Target};
pub use lower::Erasure;
pub use module::CompileModule;
pub use outcome::{module_outcome, outcome, report};
pub use parse::transfer::{Tables, Transfer};
pub use parse::{SyntaxTree, parse};
pub use render_plan::RenderPlan;
pub use rsvelte_svelte_semantic::renderer::Renderer;
pub use task::{
    Compile, PLUGIN, compile_to_javascript, lower_document, register, register_with_configuration,
};
pub use warnings::Warn;
