//! TypeScript check.

pub(crate) mod check;
pub use check::{
    Check, CheckedDocument, Documents, Hidden, Import, InMemory, LanguageDiagnostics, MapBack,
    MappedLanguage, MappedLanguages, ReadsAsJavaScript, ReadsImports, StandIn, Tsc, TypeCheckers,
    TypeScriptDocument, TypeScriptEnv, TypeScriptStandIn, TypeScriptView, placement,
    reported_lines, write_report,
};

mod extension;
mod imports;
pub use imports::imports;
mod kit;
pub use extension::{EXTENSION, NEEDS_TYPE_CHECKER, TASK, content_mapper, type_checker};
pub use kit::{Insertion, kit_insertions};
mod registration;
mod type_checker;
pub use registration::{register, register_service};
pub use type_checker::TypeChecker;
