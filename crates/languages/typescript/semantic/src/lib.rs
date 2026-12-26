//! Scopes and constant folding over JavaScript and TypeScript trees.

pub mod globals;
pub mod number;
pub mod property_key;
pub mod reference_tracker;
pub mod semantic;
pub mod static_value;

mod vendor {
    // Printed by `oracle.ts globals`, one row a line.
    #[rustfmt::skip]
    pub(crate) mod globals;
    #[rustfmt::skip]
    pub(crate) mod typescript_library;
}

pub(crate) mod computation;
pub use computation::{Resolved, register};
