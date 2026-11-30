//! The attributes of a `<script>` or `<style>` start tag, which upstream reads without
//! expressions.

use rsvelte_kernel::source::positions::Span;

/// An attribute of a `<script>` or `<style>` start tag: name and quoted value.
pub type TagAttributes = (Span, Option<Span>);

/// Where a `<script>` or `<style>` attribute ends: past the quote before its value, if any.
#[must_use]
pub fn tag_attribute_end(source_text: &str, (name, value): TagAttributes) -> u32 {
    value.map_or(name.end_offset, |value| {
        let before = (value.start_offset as usize).checked_sub(1);
        let quoted = matches!(
            before.and_then(|at| source_text.as_bytes().get(at)),
            Some(b'"' | b'\'')
        );
        value.end_offset + u32::from(quoted)
    })
}
