//! Vue check.

pub mod content_mapper;
pub(crate) mod project;

mod configuration;
mod extension;
pub use configuration::{Configuration, TypeCheckConfiguration};
pub use extension::EXTENSION;
mod registration;
pub use registration::register;
