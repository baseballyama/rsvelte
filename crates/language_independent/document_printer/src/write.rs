//! The vocabulary of [`crate::LayoutInstructions`] written straight into oxc's elements, for a
//! printer that writes its document in order. Lowering a document writes the same elements.

use oxc_formatter_core::tag::{DedentMode, Group, Tag};
use oxc_formatter_core::{
    Format, FormatContext, FormatElement, FormatOptions, Formatter, LineMode, builders,
};

/// What [`open`] starts and [`close`] ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Container {
    Group,
    /// Alternating content and separators, each in an [`Container::Entry`].
    Fill,
    Entry,
    Indent,
    /// Prettier's `dedent`: drops the innermost indentation level.
    Dedent,
}

pub fn open<C>(f: &mut Formatter<'_, '_, C>, container: Container) {
    f.write_element(FormatElement::Tag(match container {
        Container::Group => Tag::StartGroup(Group::new()),
        Container::Fill => Tag::StartFill,
        Container::Entry => Tag::StartEntry,
        Container::Indent => Tag::StartIndent,
        Container::Dedent => Tag::StartDedent(DedentMode::Level),
    }));
}

pub fn close<C>(f: &mut Formatter<'_, '_, C>, container: Container) {
    f.write_element(FormatElement::Tag(match container {
        Container::Group => Tag::EndGroup,
        Container::Fill => Tag::EndFill,
        Container::Entry => Tag::EndEntry,
        Container::Indent => Tag::EndIndent,
        Container::Dedent => Tag::EndDedent(DedentMode::Level),
    }));
}

/// Literal text, which a static string needs no copy of.
pub fn lit<C: FormatContext>(f: &mut Formatter<'_, '_, C>, s: &'static str) {
    if s.is_empty() {
    } else if is_printable_ascii(s) {
        let indent_width = f.options().indent_width();
        f.write_element(FormatElement::text(s, indent_width));
    } else {
        text(f, s);
    }
}

/// `s`, copied into `f`'s arena.
pub fn text<C: FormatContext>(f: &mut Formatter<'_, '_, C>, s: &str) {
    if s.is_empty() {
        return;
    }
    // The source's `\r\n` reaches here only in text copied from it, and oxc's printer writes line
    // breaks as `\n` only.
    let s = if s.contains('\r') {
        f.allocator().alloc_str(&s.replace("\r\n", "\n"))
    } else {
        f.allocator().alloc_str(s)
    };
    // A string never breaks its group in Prettier, even one with a line break.
    Format::fmt(&builders::text(s).without_expand_parent(), f);
}

/// The texts of `parts` one after another, which hold no carriage return, copied into `f`'s arena
/// once.
pub fn text_parts<C: FormatContext, const N: usize>(
    f: &mut Formatter<'_, '_, C>,
    parts: [&str; N],
) {
    let s = f.allocator().alloc_concat_strs_array(parts);
    if !s.is_empty() {
        Format::fmt(&builders::text(s).without_expand_parent(), f);
    }
}

/// Space when flat.
pub fn line<C>(f: &mut Formatter<'_, '_, C>) {
    f.write_element(FormatElement::Line(LineMode::SoftOrSpace));
}

/// Nothing when flat.
pub fn softline<C>(f: &mut Formatter<'_, '_, C>) {
    f.write_element(FormatElement::Line(LineMode::Soft));
}

/// Always a newline; breaks enclosing groups.
pub fn hardline<C>(f: &mut Formatter<'_, '_, C>) {
    // Prettier prints every hard line; oxc's `Hard` skips one at a line's start.
    f.write_element(FormatElement::Line(LineMode::ExactLineBreaks(
        std::num::NonZeroU32::MIN,
    )));
}

/// Always a newline, without indentation; breaks enclosing groups.
pub fn literalline<C>(f: &mut Formatter<'_, '_, C>) {
    f.write_element(FormatElement::Line(LineMode::Literal));
}

pub fn break_parent<C>(f: &mut Formatter<'_, '_, C>) {
    f.write_element(FormatElement::ExpandParent);
}

/// Every byte is in `' '..='\x7F'`, so the text is its own static node.
#[inline]
pub(crate) fn is_printable_ascii(s: &str) -> bool {
    // No early exit, so the loop vectorizes; non-ASCII text is rare.
    s.bytes()
        .fold(true, |ascii, b| ascii & (b.wrapping_sub(b' ') < 96))
}
