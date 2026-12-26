//! Svelte files in oxfmt, which would call Prettier for them.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use oxfmt::oxfmtrc::SortTailwindcssUserConfig;
use oxfmt::{HostFormatter, HostFormatters, HostTailwindSorter, HostedFile, Language};
use rsvelte_kernel::performance::stack;
use rsvelte_kernel::source::positions::LineIndex;
use rsvelte_svelte_format::tailwind::ClassSorter;
use serde_json::Value;

use crate::panic_message;

/// The Tailwind CSS of each formatted file's project.
pub trait ProjectTailwind: HostTailwindSorter + Clone + 'static {
    /// The sorter of one Svelte file, whose `options` name its project.
    fn for_file(&self, options: Value) -> Arc<dyn ClassSorter>;
}

/// oxfmt's formatters with the Svelte formatter, and `tailwind` where the configuration asks for
/// `sortTailwindcss`.
#[must_use]
pub fn hosts(tailwind: impl ProjectTailwind) -> HostFormatters {
    HostFormatters::default()
        .with(Language::Svelte, Svelte(tailwind.clone()))
        .with_tailwind_sorter(tailwind)
}

/// For a host that cannot run a project's Tailwind CSS: a file whose configuration asks for
/// `sortTailwindcss` is an error.
#[derive(Debug, Clone, Copy)]
pub struct WithoutTailwind;

const WITHOUT_TAILWIND: &str = "sortTailwindcss needs Node.js, and does not run here";

impl HostTailwindSorter for WithoutTailwind {
    fn sort(&self, _: &Value, _: Vec<String>) -> Result<Vec<String>, String> {
        Err(WITHOUT_TAILWIND.to_owned())
    }
}

impl ClassSorter for WithoutTailwind {
    fn sort(&self, _: Vec<String>) -> Result<Vec<String>, String> {
        Err(WITHOUT_TAILWIND.to_owned())
    }

    fn order(&self, _: Vec<Vec<String>>) -> Result<Vec<Vec<(String, bool)>>, String> {
        Err(WITHOUT_TAILWIND.to_owned())
    }

    fn match_attributes(&self, _: Vec<Option<String>>) -> Result<Vec<bool>, String> {
        Err(WITHOUT_TAILWIND.to_owned())
    }
}

impl ProjectTailwind for WithoutTailwind {
    fn for_file(&self, _: Value) -> Arc<dyn ClassSorter> {
        Arc::new(*self)
    }
}

struct Svelte<T>(T);

impl<T: ProjectTailwind> HostFormatter for Svelte<T> {
    fn format(&self, source_text: &str, file: &HostedFile<'_>) -> Result<String, String> {
        let mut options = options::svelte(file.config)?;
        let javascript = file.javascript;
        options.print_width = usize::from(javascript.line_width.value());
        options.sort_imports.clone_from(&javascript.sort_imports);
        options.jsdoc.clone_from(&javascript.jsdoc);
        if let Some(sort) = &javascript.sort_tailwindcss {
            let preserve_duplicates = match &file.config.sort_tailwindcss {
                Some(SortTailwindcssUserConfig::Object(tailwind)) => {
                    tailwind.preserve_duplicates == Some(true)
                }
                _ => false,
            };
            options.tailwind = Some(rsvelte_svelte_format::tailwind::Tailwind::new(
                Arc::clone(sort),
                preserve_duplicates,
                self.0.for_file(file.sorter_options()),
            ));
        }
        if let Some(name) = rsvelte_svelte_format::unported(&options) {
            return Err(unprinted(&format!("this `{name}` value")));
        }
        // oxfmt's workers do not catch a panic, and a thread outside them, such as a document API
        // caller's, may lack the stack oxc's passes need for deeply nested text.
        let formatted = std::panic::catch_unwind(AssertUnwindSafe(|| {
            stack::for_text(source_text.len(), || {
                rsvelte_svelte_format::format(source_text, &options)
            })
        }))
        .map_err(|panic| format!("the Svelte formatter panicked: {}", panic_message(&*panic)))?;
        formatted.map_err(|diagnostic| {
            let at = LineIndex::new(source_text).line_column(diagnostic.span.start_offset);
            format!("{} ({}:{})", diagnostic.message, at.line, at.column + 1)
        })
    }
}

fn unprinted(what: &str) -> String {
    format!("the Svelte formatter does not print {what} yet")
}

mod options;

#[cfg(test)]
mod tests;
