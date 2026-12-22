//! A document with layouts oxc's formatters built for the languages embedded in it, printed by
//! oxc's printer.

use oxc_allocator::{Allocator, ArenaVec};
use oxc_formatter_core::{
    CoreFormatOptions, Document, FormatContext, FormatElement, FormatSession, FormatState,
    Formatter, InputKind, Interned, LineEnding, LineMode, PrintError, PrintWidth, PrinterOptions,
    SessionServices, TailwindSorter,
};
use rsvelte_kernel::diagnostics::Unsupported;

use crate::lower::Lowered;
use crate::{LayoutInstructionIdentifier, LayoutInstructions};

#[cfg(test)]
mod tests;

/// What every embedded layout shares: the session that owns their arena and group identifiers,
/// and the layouts kept so far, which the document refers to by index.
pub struct Embedding<'x> {
    session: FormatSession<'x>,
    /// Each layout as one interned element, so the document places it without copying it.
    layouts: Vec<FormatElement<'x>>,
    options: CoreFormatOptions,
    lowered: Lowered,
}

impl std::fmt::Debug for Embedding<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Embedding")
            .field("layouts", &self.layouts.len())
            .finish_non_exhaustive()
    }
}

/// oxc's context for the elements a document writes itself: only the options.
#[derive(Debug)]
pub struct DocumentContext {
    options: CoreFormatOptions,
}

impl FormatContext for DocumentContext {
    type Options = CoreFormatOptions;

    fn options(&self) -> &CoreFormatOptions {
        &self.options
    }

    fn source_code(&self) -> &'static str {
        ""
    }
}

impl<'x> Embedding<'x> {
    #[must_use]
    pub fn new(allocator: &'x Allocator, options: CoreFormatOptions) -> Self {
        Self::with_tailwind_sorter(allocator, options, None)
    }

    /// An embedding whose layouts' Tailwind CSS classes `sorter` sorts when the document prints.
    #[must_use]
    pub fn with_tailwind_sorter(
        allocator: &'x Allocator,
        options: CoreFormatOptions,
        sorter: Option<TailwindSorter>,
    ) -> Self {
        let services = SessionServices {
            tailwind_sorter: sorter,
            ..SessionServices::default()
        };
        Self {
            session: FormatSession::with_services(allocator, InputKind::PhysicalFile, services),
            layouts: Vec::new(),
            options,
            lowered: Lowered::default(),
        }
    }

    /// The session an embedded language's formatter builds its layout in.
    #[must_use]
    pub const fn session(&self) -> &FormatSession<'x> {
        &self.session
    }

    #[must_use]
    pub const fn options(&self) -> CoreFormatOptions {
        self.options
    }

    /// `layout` without its soft line breaks: Prettier's `removeLines`.
    #[must_use]
    pub fn remove_soft_lines(
        &self,
        layout: ArenaVec<'x, FormatElement<'x>>,
    ) -> ArenaVec<'x, FormatElement<'x>> {
        let context = DocumentContext {
            options: self.options,
        };
        let mut state = FormatState::new_with_session(context, self.session.clone());
        let mut f = Formatter::new(&mut state);
        f.remove_soft_lines(|f| f.write_elements(layout));
        f.into_vec()
    }

    /// `layout` as one element, without the hard lines that end it, as Prettier strips an
    /// embedded part's trailing hard lines: the document puts its own line after the part.
    #[must_use]
    pub fn kept(mut layout: ArenaVec<'x, FormatElement<'x>>) -> FormatElement<'x> {
        strip_trailing_hard_lines(&mut layout);
        FormatElement::Interned(Interned::new(layout))
    }

    /// Writes [`Embedding::kept`] of `layout` into `docs`.
    pub fn keep(
        &mut self,
        docs: &mut LayoutInstructions,
        layout: ArenaVec<'x, FormatElement<'x>>,
    ) -> LayoutInstructionIdentifier {
        self.place(docs, Self::kept(layout))
    }

    /// `element` as a document of `docs`.
    pub fn place(
        &mut self,
        docs: &mut LayoutInstructions,
        element: FormatElement<'x>,
    ) -> LayoutInstructionIdentifier {
        let index = self.layouts.len() as u32;
        self.layouts.push(element);
        docs.embedded(index)
    }

    /// The state a document's elements are written in, in order, with [`Embedding::write`] and
    /// [`crate::write`].
    #[must_use]
    pub fn state(&self) -> FormatState<'x, DocumentContext> {
        let context = DocumentContext {
            options: self.options,
        };
        FormatState::new_with_session(context, self.session.clone())
    }

    /// What `f` wrote from `start` on, taken off it into a document of `docs`, for a printer that
    /// still builds the document around it.
    pub fn capture(
        &mut self,
        docs: &mut LayoutInstructions,
        f: &mut Formatter<'_, 'x, DocumentContext>,
        start: usize,
    ) -> LayoutInstructionIdentifier {
        let written = &f.elements()[start..];
        if written.is_empty() {
            return docs.nil();
        }
        let layout = ArenaVec::from_iter_in(written.iter().cloned(), &*f);
        f.replace_end(start, &[]);
        self.place(docs, FormatElement::Interned(Interned::new(layout)))
    }

    /// Writes the document `d` of `docs` to `f`.
    pub fn write(
        &mut self,
        docs: &LayoutInstructions,
        d: LayoutInstructionIdentifier,
        f: &mut Formatter<'_, 'x, DocumentContext>,
    ) {
        docs.lower(d, &self.layouts, &mut self.lowered, f);
    }

    /// Prints the document `root` of `docs` with every `\n` as a line feed. `source_len` is the
    /// length of the text it formats, which sizes the output.
    ///
    /// # Errors
    ///
    /// [`Unsupported`] when oxc's printer rejects the document.
    pub fn print(
        mut self,
        docs: &LayoutInstructions,
        root: LayoutInstructionIdentifier,
        source_len: usize,
    ) -> Result<String, Unsupported> {
        let mut state = self.state();
        let mut formatter = Formatter::new(&mut state);
        self.write(docs, root, &mut formatter);
        let elements = formatter.into_vec();
        self.finish(elements, source_len)
    }

    /// Prints `elements`, written in a [`Embedding::state`], with every `\n` as a line feed.
    /// `source_len` is the length of the text they format, which sizes the output.
    ///
    /// # Errors
    ///
    /// [`Unsupported`] when oxc's printer rejects the document.
    pub fn finish(
        self,
        elements: ArenaVec<'x, FormatElement<'x>>,
        source_len: usize,
    ) -> Result<String, Unsupported> {
        let options = self.options;
        let print = PrinterOptions::default()
            .with_print_width(PrintWidth::new(u32::from(options.line_width.value())))
            .with_indent_style(options.indent_style)
            .with_indent_width(options.indent_width)
            .with_line_ending(LineEnding::Lf);
        Ok(
            Document::new(elements, self.session.take_sorted_tailwind_classes())
                .print(source_len, print)
                .map_err(|PrintError::InvalidDocument(_)| {
                    Unsupported::nowhere("a document oxc's printer rejects")
                })?
                .into_code(),
        )
    }
}

/// Removes the hard lines at the end of `layout`, also inside the tags that close it.
fn strip_trailing_hard_lines(layout: &mut ArenaVec<'_, FormatElement<'_>>) {
    let mut end = layout.len();
    while let Some(at) = end.checked_sub(1) {
        match &layout[at] {
            FormatElement::Tag(tag) if tag.is_end() => {}
            FormatElement::Line(
                LineMode::Hard
                | LineMode::HardWithoutExpand
                | LineMode::Empty
                | LineMode::ExactLineBreaks(_)
                | LineMode::Literal,
            ) => {
                layout.remove(at);
            }
            _ => return,
        }
        end = at;
    }
}
