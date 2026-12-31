//! What an editor shows of a Svelte component, as the official Svelte language server shows it.

use rsvelte_kernel::computation::plugins::{Dependency, Plugin};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_svelte_syntax::syntax_tree::{Range, TemplateNode};

mod asked;
pub mod completion;
mod elements;
pub mod emmet;
pub mod extract;
pub mod folding;
pub mod highlight;
pub mod hover;
pub mod ignore;
pub mod imports;
pub mod indentation;
pub mod linked_editing;
pub mod markup;
mod outline;
pub mod selection;
pub mod snippets;
pub mod stylesheet;
pub mod sveltekit_files;
pub mod symbols;
pub mod tag_close;
pub mod tags;

static PLUGIN: Plugin = Plugin {
    identifier: "svelte.editor",
    version: env!("CARGO_PKG_VERSION"),
    dependencies: &[Dependency {
        identifier: "svelte.syntax",
        requirement: concat!("=", env!("CARGO_PKG_VERSION")),
    }],
};

pub fn register(registry: &mut Registry) {
    registry.plugin(&PLUGIN);
    rsvelte_svelte_syntax::register(registry);
    registry.task(completion::Completions);
    registry.task(emmet::Expansions);
    registry.task(stylesheet::colors::StylesheetColors);
    registry.task(stylesheet::folding::StylesheetFolding);
    registry.task(stylesheet::highlight::StylesheetHighlights);
    registry.task(stylesheet::hover::StylesheetHovers);
    registry.task(stylesheet::completion::task::StylesheetCompletions);
    registry.task(stylesheet::emmet::StylesheetExpansions);
    registry.task(stylesheet::selection::StylesheetSelections);
    registry.task(stylesheet::symbols::StylesheetSymbols);
    registry.task(folding::Folding);
    registry.task(hover::Hovers);
    registry.task(linked_editing::LinkedEditing);
    registry.task(selection::Selections);
    registry.task(symbols::Symbols);
    registry.task(tag_close::TagClose);
}

/// Whether JavaScript's `\s` matches `c`.
const fn is_javascript_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// The fragments directly inside `node`.
pub(crate) fn fragments(node: &TemplateNode) -> impl Iterator<Item = Range> {
    let fragments = match *node {
        TemplateNode::Element { children, .. } => [Some(children), None, None],
        TemplateNode::If {
            consequent,
            alternate,
            ..
        } => [Some(consequent), alternate, None],
        TemplateNode::Each {
            body,
            fallback,
            has_fallback,
            ..
        } => [Some(body), has_fallback.then_some(fallback), None],
        TemplateNode::Key { body, .. } | TemplateNode::Snippet { body, .. } => {
            [Some(body), None, None]
        }
        TemplateNode::Await {
            pending,
            then,
            catch,
            ..
        } => [Some(pending), Some(then), Some(catch)],
        _ => [None, None, None],
    };
    fragments.into_iter().flatten()
}
