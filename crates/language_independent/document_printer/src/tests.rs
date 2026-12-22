use oxc_allocator::Allocator;
use oxc_formatter_core::{CoreFormatOptions, IndentStyle, LineWidth};

use crate::{Embedding, LayoutInstructionIdentifier, LayoutInstructions};

fn call(d: &mut LayoutInstructions, arguments: &[&str]) -> LayoutInstructionIdentifier {
    let open = d.lit("f(");
    let mut inner = Vec::new();
    for (i, a) in arguments.iter().enumerate() {
        if i > 0 {
            inner.push(d.lit(","));
            inner.push(d.line());
        }
        inner.push(d.text(a));
    }
    let inner = d.concat(&inner);
    let soft = d.softline();
    let body = d.concat(&[soft, inner]);
    let body = d.indent(body);
    let soft2 = d.softline();
    let close = d.lit(")");
    d.group(&[open, body, soft2, close])
}

/// Prints `root` the way the formatters do, with oxc's printer.
fn print(
    d: &LayoutInstructions,
    root: LayoutInstructionIdentifier,
    options: CoreFormatOptions,
) -> String {
    let allocator = Allocator::default();
    Embedding::new(&allocator, options)
        .print(d, root, 0)
        .expect("oxc's printer takes the document")
}

fn width(columns: u16) -> CoreFormatOptions {
    CoreFormatOptions {
        line_width: LineWidth::try_from(columns).expect("a valid width"),
        ..CoreFormatOptions::default()
    }
}

#[test]
fn group_prints_flat_when_it_fits_and_breaks_otherwise() {
    let mut d = LayoutInstructions::new();
    let g = call(&mut d, &["a", "b"]);
    assert_eq!(print(&d, g, width(80)), "f(a, b)");
    let mut d = LayoutInstructions::new();
    let long = "x".repeat(50);
    let g = call(&mut d, &[&long, &long]);
    assert_eq!(
        print(&d, g, width(80)),
        format!("f(\n  {long},\n  {long}\n)")
    );
}

#[test]
fn hardline_breaks_enclosing_groups() {
    let mut d = LayoutInstructions::new();
    let a = d.lit("a");
    let hard = d.hardline();
    let b = d.lit("b");
    let inner = d.concat(&[a, hard, b]);
    let indentation = d.indent(inner);
    let line = d.line();
    let group = d.group(&[indentation, line]);
    let options = CoreFormatOptions {
        indent_style: IndentStyle::Tab,
        ..width(80)
    };
    assert_eq!(print(&d, group, options), "a\n\tb\n");
}

#[test]
fn text_parts_is_the_text_of_its_parts_joined() {
    let mut d = LayoutInstructions::new();
    let a = d.text_parts(&["</", "div", ">"]);
    let b = d.text_parts(&[]);
    let root = d.concat(&[a, b]);
    assert_eq!(print(&d, root, width(80)), "</div>");
}

#[test]
fn literal_line_keeps_trailing_space_and_skips_indentation() {
    let mut d = LayoutInstructions::new();
    let a = d.lit("a ");
    let l = d.literalline();
    let b = d.lit("b");
    let inner = d.concat(&[a, l, b]);
    let indentation = d.indent(inner);
    assert_eq!(print(&d, indentation, width(80)), "a \nb");
}

#[test]
fn fill_packs_words() {
    let mut d = LayoutInstructions::new();
    let mut items = Vec::new();
    for i in 0..30 {
        if i > 0 {
            items.push(d.line());
        }
        items.push(d.lit("word"));
    }
    let f = d.fill(&items);
    let options = width(20);
    let out = print(&d, f, options);
    assert!(out.lines().all(|l| l.len() <= 20), "{out}");
    assert_eq!(out.lines().next().unwrap(), "word word word word");
}

#[test]
fn fill_breaks_the_separator_after_content_holding_a_broken_group() {
    let mut d = LayoutInstructions::new();
    let a = d.lit("a");
    let line = d.line();
    let b = d.lit("b");
    let broken = d.break_parent();
    let content = d.group(&[a, line, b, broken]);
    let sep = d.line();
    let c = d.lit("c");
    let filled = d.fill(&[content, sep, c]);
    assert_eq!(print(&d, filled, width(80)), "a\nb\nc");
}

#[test]
fn if_break_follows_a_named_group() {
    let mut d = LayoutInstructions::new();
    let identifier = d.new_group_identifier();
    let long = d.text(&"x".repeat(90));
    let l = d.line();
    let g = d.group_with_identifier(&[long, l], identifier);
    let yes = d.lit("broken");
    let no = d.lit("flat");
    let ib = d.if_break_of(yes, no, identifier);
    let root = d.concat(&[g, ib]);
    assert!(print(&d, root, width(80)).ends_with("\nbroken"));
}
