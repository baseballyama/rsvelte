//! Svelte lint.

mod lint;
pub use lint::lint;

mod computation;
mod configuration;
pub use configuration::{Configuration, ConfiguredRule, Directives, definition};
mod extension;
pub use extension::EXTENSION;
mod host_rule;
mod outside_reads;
pub use outside_reads::read_outside_script;
mod pattern;
pub mod project;
pub mod rule;
mod rules;
pub use rules::{RUNE_GLOBALS, reporting as reporting_rules};
mod settings;
pub use rsvelte_svelte_compile::svelte_config::{
    self, ExperimentalAsync, Kit, KitFiles, SvelteConfig, Warning, WarningHandler,
};
pub use settings::{CompileOptions, LintSettings, Postcss};
mod task;
mod words;
pub use task::{
    Lint, PLUGIN, register, register_artifacts, register_type_provider, register_with_configuration,
};
pub mod types;
