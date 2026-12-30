//! The Svelte linter's configurations, each shared by the files oxlint gives the same values.

use std::sync::{Arc, PoisonError, RwLock};

use oxc_linter::{AllowWarnDeny, EnabledHostRule, HostFile};
use rsvelte_kernel::diagnostics::Severity;
use rsvelte_svelte_lint::{Configuration, Directives, LintSettings};
use rsvelte_typescript_semantic::globals::{Declared, Setting};
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::{RawValue, to_raw_value};

use super::PLUGIN;

/// Bounds what a language server keeps while its user edits the configuration, and the search for
/// a file's. A run has one configuration per combination of `overrides`.
const LIMIT: usize = 64;

/// The configurations built so far, each with the values it was built from.
#[derive(Default)]
pub(super) struct Configurations(RwLock<Vec<(Values, Arc<Configuration>)>>);

impl Configurations {
    /// The configuration of `file`, built once for all files with the same values.
    pub(super) fn of(&self, file: &HostFile<'_>) -> Arc<Configuration> {
        let built = self.0.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(configuration) = find(&built, file) {
            return configuration;
        }
        drop(built);
        let mut built = self.0.write().unwrap_or_else(PoisonError::into_inner);
        // Another thread may have built it since.
        if let Some(configuration) = find(&built, file) {
            return configuration;
        }
        let configuration = Arc::new(configuration(file));
        if built.len() == LIMIT {
            built.clear();
        }
        built.push((Values::of(file), Arc::clone(&configuration)));
        configuration
    }
}

fn find(built: &[(Values, Arc<Configuration>)], file: &HostFile<'_>) -> Option<Arc<Configuration>> {
    (built.iter())
        .find(|(values, _)| values.are_of(file))
        .map(|(_, configuration)| Arc::clone(configuration))
}

/// Everything [`configuration`] reads of a file.
struct Values {
    rules: Vec<RuleValues>,
    settings: Option<Value>,
    env: Vec<String>,
    globals: Vec<(String, Option<bool>)>,
    report_unused_directives: Option<AllowWarnDeny>,
}

struct RuleValues {
    plugin: String,
    name: String,
    severity: AllowWarnDeny,
    options: Vec<Value>,
}

impl Values {
    fn of(file: &HostFile<'_>) -> Self {
        Self {
            rules: file.rules.iter().map(RuleValues::of).collect(),
            settings: settings(file).cloned(),
            env: file.env.iter().map(|&name| name.to_owned()).collect(),
            globals: (file.globals.iter())
                .map(|&(name, writable)| (name.to_owned(), writable))
                .collect(),
            report_unused_directives: file.report_unused_directives,
        }
    }

    fn are_of(&self, file: &HostFile<'_>) -> bool {
        self.report_unused_directives == file.report_unused_directives
            && self.env == file.env
            && self.settings.as_ref() == settings(file)
            && self.rules.len() == file.rules.len()
            && self.rules.iter().zip(file.rules).all(|(a, b)| a.are_of(b))
            && self.globals.len() == file.globals.len()
            && (self.globals.iter().zip(&file.globals)).all(|(a, b)| a.0 == b.0 && a.1 == b.1)
    }
}

impl RuleValues {
    fn of(rule: &EnabledHostRule<'_>) -> Self {
        Self {
            plugin: rule.plugin.to_owned(),
            name: rule.name.to_owned(),
            severity: rule.severity,
            options: rule.options.to_vec(),
        }
    }

    fn are_of(&self, rule: &EnabledHostRule<'_>) -> bool {
        self.name == rule.name
            && self.plugin == rule.plugin
            && self.severity == rule.severity
            && self.options == rule.options
    }
}

/// `settings.svelte`.
fn settings<'c>(file: &HostFile<'c>) -> Option<&'c Value> {
    file.settings?.get(PLUGIN)
}

/// The Svelte linter's configuration of `file`: its rules, `settings.svelte`, the globals `env`
/// and `globals` declare, and oxlint's directive comments. oxlint has checked the options and the
/// settings when it read the configuration.
fn configuration(file: &HostFile<'_>) -> Configuration {
    let settings = settings(file)
        .and_then(|settings| LintSettings::deserialize(settings).ok())
        .unwrap_or_default();
    let mut configuration = Configuration::new(settings);
    configuration.declare_globals(globals(file));
    configuration.directives(Directives::Oxlint {
        report_unused: file.report_unused_directives.map(severity),
    });
    for rule in file.rules {
        let name = if rule.plugin == PLUGIN {
            format!("{PLUGIN}/{}", rule.name)
        } else {
            rule.name.to_owned()
        };
        let options: Vec<Box<RawValue>> = (rule.options.iter())
            .filter_map(|option| to_raw_value(option).ok())
            .collect();
        // A rule that needs options and has none does nothing, as in oxlint, which has checked
        // the options it was given.
        let _needs_options = configuration.rule(&name, severity(rule.severity), &options, &[]);
    }
    configuration
}

const fn severity(severity: AllowWarnDeny) -> Severity {
    match severity {
        AllowWarnDeny::Deny => Severity::Error,
        AllowWarnDeny::Warn | AllowWarnDeny::Allow => Severity::Warning,
    }
}

/// The globals of `file`: those of each environment `env` turns on, from oxlint's own table, and
/// then `globals` over them.
fn globals(file: &HostFile<'_>) -> Declared {
    let environments = (file.env.iter())
        .filter_map(|env| javascript_globals::GLOBALS.get(env))
        .flat_map(|set| {
            set.keys()
                .map(move |&name| (name, Setting::flag(set.get(name) == Some(&true))))
        });
    let configured = file
        .globals
        .iter()
        .map(|&(name, writable)| (name, writable.map_or(Setting::Off, Setting::flag)));
    Declared::with_settings(environments.chain(configured))
}

#[cfg(test)]
mod tests;
