//! Formats a component the way prettier 3 formats a `.vue` file.
//!
//! The options are `printWidth: 80`, two-space indentation, `htmlWhitespaceSensitivity: "css"`,
//! `bracketSameLine: false` and `vueIndentScriptAndStyle: false`. This is prettier's HTML printer
//! (`language-html`), not a Vue-specific one: the file is an HTML document whose root elements
//! are the blocks.
//!
//! The port keeps prettier's two stages. `Tree::build` is `print-preprocess` (whitespace
//! extraction, CSS display, space sensitivity, simple-element merging) over a tree of its own,
//! since the preprocessing rewrites text and removes nodes. `Printer` is `printChildren`,
//! `printElement` and the tag helpers of `print/tag.js`, one function per upstream function,
//! each writing oxc's elements in order.
//! Script bodies and template expressions go through `oxc_formatter`, each in the root oxc's own
//! Vue formatter gives it, style bodies through `oxc_formatter_css`, and oxc's printer prints the
//! elements. Anything neither covers is an [`Unsupported`] error, never an approximation.

use std::borrow::Cow;

use oxc_allocator::Allocator;
use oxc_formatter::JsFormatOptions;
use oxc_formatter_core::{
    CoreFormatOptions, Formatter, IndentStyle, IndentWidth, LineEnding, LineWidth,
};
use rsvelte_document_printer::write::{self, Container};
use rsvelte_document_printer::{DocumentContext, Embedding};
use rsvelte_kernel::diagnostics::Unsupported;
use rsvelte_kernel::index::IndexVector;
use rsvelte_kernel::newtype_index;
use rsvelte_kernel::source::positions::{LineIndex, Span};
use rsvelte_vue_syntax::syntax_tree::{Attribute, SingleFileComponent, TagAttributes};

type R<T> = Result<T, Unsupported>;

const PRINT_WIDTH: usize = 80;
const TAB_WIDTH: usize = 2;

/// # Errors
///
/// [`Unsupported`] if the component holds a construct this formatter does not print.
/// `lines` is `source_text`'s, which the pipeline builds once per document.
pub(crate) fn format(
    component: &SingleFileComponent,
    source_text: &str,
    lines: &LineIndex,
) -> R<String> {
    let tree = Tree::build(component, source_text, lines)?;
    let allocator = Allocator::default();
    let core = core_options();
    let embedding = Embedding::new(&allocator, core);
    let mut state = embedding.state();
    let mut p = Printer {
        component,
        source_text,
        tree: &tree,
        out: Formatter::new(&mut state),
        embedding,
        options: JsFormatOptions {
            line_width: core.line_width,
            ..JsFormatOptions::default()
        },
    };
    write::open(&mut p.out, Container::Group);
    p.children(NodeIdentifier::ROOT)?;
    write::close(&mut p.out, Container::Group);
    write::hardline(&mut p.out);
    let elements = p.out.into_vec();
    p.embedding.finish(elements, source_text.len())
}

/// Prettier's defaults, which are the only options this port prints.
fn core_options() -> CoreFormatOptions {
    CoreFormatOptions {
        indent_style: IndentStyle::Space,
        indent_width: IndentWidth::try_from(TAB_WIDTH as u8).expect("2 is an indent width"),
        line_width: LineWidth::try_from(PRINT_WIDTH as u16).expect("80 is a line width"),
        line_ending: LineEnding::Lf,
    }
}

newtype_index!(
    /// A node of the preprocessed [`Tree`].
    struct NodeIdentifier;
    const ROOT = 0;
);

#[derive(Debug)]
enum NodeKind<'a> {
    Root,
    Element {
        name: &'a str,
        attributes: Attributes<'a>,
        embed: Embed,
    },
    Text(Cow<'a, str>),
    /// `{{ … }}`, at its whole span.
    Interpolation(Span),
}

#[derive(Debug, Clone, Copy)]
enum Attributes<'a> {
    Template(&'a [Attribute]),
    Block(&'a [TagAttributes]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Embed {
    None,
    /// The script's content.
    Script(Span),
    Style(usize),
}

#[derive(Debug)]
struct Node<'a> {
    kind: NodeKind<'a>,
    /// `None` for the root.
    parent: Option<NodeIdentifier>,
    children: Vec<NodeIdentifier>,
    prev: Option<NodeIdentifier>,
    next: Option<NodeIdentifier>,
    /// `sourceSpan`.
    span: Span,
    /// `startSourceSpan.end`, for an element.
    open_end: u32,
    /// `endSourceSpan.start`, for an element with an end tag.
    close_start: Option<u32>,
    display: &'static str,
    /// `hasLeadingSpaces`, `hasTrailingSpaces`, `hasDanglingSpaces`.
    has: Sides,
    /// `isLeadingSpaceSensitive`, `isTrailingSpaceSensitive`, `isDanglingSpaceSensitive`.
    sensitive: Sides,
    self_closing: bool,
}

/// Whitespace facts about a node's two sides and, for a container, its empty inside.
#[derive(Debug, Clone, Copy, Default)]
struct Sides {
    leading: bool,
    trailing: bool,
    dangling: bool,
}

impl<'a> Node<'a> {
    const fn new(kind: NodeKind<'a>, parent: Option<NodeIdentifier>, span: Span) -> Self {
        Node {
            kind,
            parent,
            children: Vec::new(),
            prev: None,
            next: None,
            span,
            open_end: span.end_offset,
            close_start: None,
            display: "inline",
            has: Sides {
                leading: false,
                trailing: false,
                dangling: false,
            },
            sensitive: Sides {
                leading: false,
                trailing: false,
                dangling: false,
            },
            self_closing: false,
        }
    }
}

/// The preprocessed document (`print-preprocess.js`).
#[derive(Debug)]
struct Tree<'a> {
    nodes: IndexVector<NodeIdentifier, Node<'a>>,
    lines: &'a LineIndex,
    source_text: &'a str,
}

/// Only HTML's ASCII whitespace, which is Rust's.
const fn only_ws(s: &str) -> bool {
    s.trim_ascii().is_empty()
}

struct Printer<'a, 'd, 'x> {
    component: &'a SingleFileComponent,
    source_text: &'a str,
    tree: &'a Tree<'a>,
    /// The document's elements so far, in order.
    out: Formatter<'d, 'x, DocumentContext>,
    embedding: Embedding<'x>,
    options: JsFormatOptions,
}

mod javascript;

mod tree;
mod whitespace;

mod attributes;
mod children;
mod print;
mod tags;
