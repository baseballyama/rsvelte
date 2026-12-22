//! Lowers a document to `oxc_formatter_core`'s elements, so that oxc's printer prints it together
//! with the layouts oxc's own formatters build for the languages embedded in it.

use oxc_formatter_core::tag::{Condition, Group, Tag};
use oxc_formatter_core::{FormatElement, Formatter, GroupId, PrintMode};

use crate::write::{self, Container};
use crate::{GroupIdentifier, LayoutInstructionIdentifier, LayoutInstructions, LineKind, Node};

/// What is left to write.
enum Step {
    Node(LayoutInstructionIdentifier),
    /// A tag, such as the end of a node already opened.
    Tag(Tag),
    /// The end of a container already opened.
    Container(Container),
    /// A fill's item, in its entry.
    Entry(LayoutInstructionIdentifier),
}

/// What lowering keeps from one document to the next part of it it writes.
#[derive(Default)]
pub(crate) struct Lowered {
    /// oxc's identifier of each named group, made when it is first written.
    groups: Vec<Option<GroupId>>,
    /// Documents nest as deep as their input, so the walk keeps its own stack.
    stack: Vec<Step>,
}

struct Lowering<'d, 'e, 'a> {
    docs: &'d LayoutInstructions,
    embedded: &'e [FormatElement<'a>],
    lowered: &'d mut Lowered,
}

impl LayoutInstructions {
    /// Writes the document `root` to `f`, with `embedded[i]` for each
    /// [`LayoutInstructions::embedded`] node of index `i`.
    ///
    /// # Panics
    ///
    /// If an embedded node's index is not in `embedded`.
    pub(crate) fn lower<'a, C: oxc_formatter_core::FormatContext>(
        &self,
        root: LayoutInstructionIdentifier,
        embedded: &[FormatElement<'a>],
        lowered: &mut Lowered,
        f: &mut Formatter<'_, 'a, C>,
    ) {
        lowered.groups.resize(self.groups as usize + 1, None);
        lowered.stack.push(Step::Node(root));
        let mut lowering = Lowering {
            docs: self,
            embedded,
            lowered,
        };
        while let Some(step) = lowering.lowered.stack.pop() {
            match step {
                Step::Node(identifier) => lowering.node(identifier, f),
                Step::Tag(tag) => f.write_element(FormatElement::Tag(tag)),
                Step::Container(container) => write::close(f, container),
                Step::Entry(identifier) => {
                    write::open(f, Container::Entry);
                    lowering.push(Step::Tag(Tag::EndEntry));
                    lowering.push(Step::Node(identifier));
                }
            }
        }
    }
}

impl<'a> Lowering<'_, '_, 'a> {
    fn node<C: oxc_formatter_core::FormatContext>(
        &mut self,
        identifier: LayoutInstructionIdentifier,
        f: &mut Formatter<'_, 'a, C>,
    ) {
        match self.docs.nodes[identifier.0 as usize] {
            Node::Static(s) => write::lit(f, s),
            n @ Node::Text { .. } => write::text(f, self.docs.str_of(n)),
            Node::Line(LineKind::Normal) => write::line(f),
            Node::Line(LineKind::Soft) => write::softline(f),
            Node::Line(LineKind::Hard) => write::hardline(f),
            Node::Line(LineKind::Literal) => write::literalline(f),
            Node::BreakParent => write::break_parent(f),
            Node::Embedded(index) => f.write_element(self.embedded[index as usize].clone()),
            Node::Concat { start, len } => self.children(start, len, Step::Node),
            Node::Group {
                start,
                len,
                identifier,
            } => {
                match identifier {
                    None => self.open(f, Container::Group),
                    Some(g) => {
                        let group = Group::new().with_id(Some(self.group(g, f)));
                        f.write_element(FormatElement::Tag(Tag::StartGroup(group)));
                        self.push(Step::Tag(Tag::EndGroup));
                    }
                }
                self.children(start, len, Step::Node);
            }
            Node::Fill { start, len } => {
                self.open(f, Container::Fill);
                self.children(start, len, Step::Entry);
            }
            Node::Indent(d) => {
                self.open(f, Container::Indent);
                self.push(Step::Node(d));
            }
            Node::Dedent(d) => {
                self.open(f, Container::Dedent);
                self.push(Step::Node(d));
            }
            Node::IfBreak {
                broken,
                flat,
                group,
            } => {
                let id = Some(self.group(group, f));
                // Pushed in this order, the broken branch is written first.
                for (mode, d) in [(PrintMode::Flat, flat), (PrintMode::Expanded, broken)] {
                    self.push(Step::Tag(Tag::EndConditionalContent));
                    self.push(Step::Node(d));
                    let start =
                        Tag::StartConditionalContent(Condition::new(mode).with_group_id(id));
                    self.push(Step::Tag(start));
                }
            }
            Node::IndentIfBreak { document, group } => {
                let id = self.group(group, f);
                f.write_element(FormatElement::Tag(Tag::StartIndentIfGroupBreaks(id)));
                self.push(Step::Tag(Tag::EndIndentIfGroupBreaks(id)));
                self.push(Step::Node(document));
            }
        }
    }

    fn push(&mut self, step: Step) {
        self.lowered.stack.push(step);
    }

    /// Writes the start of `container` and leaves its end to write after what is pushed next.
    fn open<C>(&mut self, f: &mut Formatter<'_, 'a, C>, container: Container) {
        write::open(f, container);
        self.push(Step::Container(container));
    }

    fn children(&mut self, start: u32, len: u32, step: fn(LayoutInstructionIdentifier) -> Step) {
        let children = self.docs.children(start, len);
        (self.lowered.stack).extend(children.iter().rev().map(|&k| step(k)));
    }

    fn group<C>(&mut self, g: GroupIdentifier, f: &Formatter<'_, 'a, C>) -> GroupId {
        *self.lowered.groups[g.0.get() as usize]
            .get_or_insert_with(|| f.state().group_id("document"))
    }
}

impl LayoutInstructions {
    fn children(&self, start: u32, len: u32) -> &[LayoutInstructionIdentifier] {
        &self.children[start as usize..(start + len) as usize]
    }

    fn str_of(&self, n: Node) -> &str {
        match n {
            Node::Static(s) => s,
            Node::Text { start, len, .. } => &self.buffer[start as usize..(start + len) as usize],
            _ => "",
        }
    }
}
