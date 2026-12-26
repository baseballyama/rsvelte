//! Browser bindings for language tasks.

#[cfg(feature = "check")]
pub mod check;
#[cfg(feature = "compiler")]
pub mod compiler;
#[cfg(feature = "playground")]
pub mod computation;
#[cfg(feature = "playground")]
pub use computation::run_pipeline;
#[cfg(feature = "tools")]
pub mod tools;
