//! The ranges an editor grows a selection through in a component's markup and style sheet.

use rsvelte_svelte_editor::{selection, stylesheet};
use tower_lsp_server::gen_lsp_types::{Position, SelectionRange, Uri};

use super::Svelte;
use crate::release::language_server::convert;

impl Svelte {
    /// The ranges at each position, or `None` when one is in a script or outside every node, so
    /// that the next server answers as the official server's next plugin does.
    pub(super) fn selection_ranges(
        &self,
        uri: &Uri,
        positions: &[Position],
    ) -> Option<Vec<SelectionRange>> {
        let plugins = self.plugins.borrow().clone();
        self.answer(uri, |component, text| {
            let sheet = stylesheet::of(component, text).ok().flatten();
            let lines = convert::lines(text);
            (positions.iter())
                .map(|at| {
                    let offset = lines.offset(at.line + 1, at.character)?;
                    // The markup's part answers first, and nothing in the style sheet.
                    let markup = selection::ranges(component, text, offset)
                        .filter(|_| plugins.svelte.selection_range.enable);
                    let sheet = sheet.filter(|_| plugins.stylesheet.selection_range.enable);
                    let ranges = markup.or_else(|| {
                        sheet.and_then(|sheet| stylesheet::selection::ranges(sheet, text, offset))
                    })?;
                    // Each range holds the ones inside it, so build from the outermost in.
                    (ranges.into_iter().rev()).fold(None, |parent, span| {
                        Some(SelectionRange {
                            range: convert::range(&lines, span),
                            parent: parent.map(Box::new),
                        })
                    })
                })
                .collect()
        })
        .flatten()
    }
}
