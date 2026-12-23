use oxc_allocator::Allocator;
use oxc_formatter_core::tag::Tag;
use oxc_formatter_core::{CoreFormatOptions, FormatElement, Formatter, IndentWidth, LineMode};

use super::Embedding;
use crate::write::{self, Container};

#[test]
fn a_part_that_ends_with_a_hard_line_takes_the_document_line_after_it() {
    let allocator = Allocator::default();
    let embedding = Embedding::new(&allocator, CoreFormatOptions::default());
    let mut state = embedding.state();
    let mut f = Formatter::new(&mut state);
    // A style sheet that ends with a `//` comment ends with a hard line, inside an indent.
    let part = f.format_to_vec(|f| {
        f.write_element(FormatElement::Tag(Tag::StartIndent));
        f.write_element(FormatElement::text("// one", IndentWidth::default()));
        f.write_element(FormatElement::Line(LineMode::Hard));
        f.write_element(FormatElement::Tag(Tag::EndIndent));
    });
    write::lit(&mut f, "<");
    f.write_element(Embedding::kept(part));
    write::hardline(&mut f);
    write::lit(&mut f, ">");
    let elements = f.into_vec();
    assert_eq!(embedding.finish(elements, 16).as_deref(), Ok("<// one\n>"));
}

#[test]
fn a_part_written_twice_prints_twice() {
    let allocator = Allocator::default();
    let embedding = Embedding::new(&allocator, CoreFormatOptions::default());
    let mut state = embedding.state();
    let mut f = Formatter::new(&mut state);
    let part = f.format_to_vec(|f| {
        f.write_element(FormatElement::text("a", IndentWidth::default()));
        f.write_element(FormatElement::Line(LineMode::SoftOrSpace));
        f.write_element(FormatElement::text("b", IndentWidth::default()));
    });
    let part = Embedding::kept(part);
    let group = write::group_id(&f);
    write::open(&mut f, Container::NamedGroup(group));
    f.write_element(part.clone());
    write::lit(&mut f, ",");
    let (broken, flat) = (part.clone(), part);
    write::if_break(
        &mut f,
        group,
        |f| f.write_element(broken),
        |f| f.write_element(flat),
    );
    write::close(&mut f, Container::NamedGroup(group));
    let elements = f.into_vec();
    assert_eq!(embedding.finish(elements, 16).as_deref(), Ok("a b,a b"));
}
