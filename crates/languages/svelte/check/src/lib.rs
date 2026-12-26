//! Svelte type checking through a source-mapped TypeScript projection.

mod compiler;
mod configuration;
mod extension;
pub use configuration::{Configuration, TypeCheckConfiguration};
pub use extension::EXTENSION;
mod registration;
pub use registration::{TASK, register, register_in_memory};
