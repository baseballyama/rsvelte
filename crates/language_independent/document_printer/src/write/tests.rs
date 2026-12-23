use oxc_allocator::Allocator;
use oxc_formatter_core::{CoreFormatOptions, Formatter, IndentStyle, LineWidth};

use super::{Container, close, open};
use crate::{DocumentContext, Embedding, write};

type F<'f, 'x> = Formatter<'f, 'x, DocumentContext>;

/// Prints what `write` writes the way the formatters do, with oxc's printer.
fn print(options: CoreFormatOptions, write: impl FnOnce(&mut F<'_, '_>)) -> String {
    let allocator = Allocator::default();
    let embedding = Embedding::new(&allocator, options);
    let mut state = embedding.state();
    let mut f = Formatter::new(&mut state);
    write(&mut f);
    let elements = f.into_vec();
    embedding
        .finish(elements, 0)
        .expect("oxc's printer takes the document")
}

fn width(columns: u16) -> CoreFormatOptions {
    CoreFormatOptions {
        line_width: LineWidth::try_from(columns).expect("a valid width"),
        ..CoreFormatOptions::default()
    }
}

fn call(f: &mut F<'_, '_>, arguments: &[&str]) {
    open(f, Container::Group);
    write::lit(f, "f(");
    open(f, Container::Indent);
    write::softline(f);
    for (i, a) in arguments.iter().enumerate() {
        if i > 0 {
            write::lit(f, ",");
            write::line(f);
        }
        write::text(f, a);
    }
    close(f, Container::Indent);
    write::softline(f);
    write::lit(f, ")");
    close(f, Container::Group);
}

#[test]
fn group_prints_flat_when_it_fits_and_breaks_otherwise() {
    assert_eq!(print(width(80), |f| call(f, &["a", "b"])), "f(a, b)");
    let long = "x".repeat(50);
    assert_eq!(
        print(width(80), |f| call(f, &[&long, &long])),
        format!("f(\n  {long},\n  {long}\n)")
    );
}

#[test]
fn hardline_breaks_enclosing_groups() {
    let options = CoreFormatOptions {
        indent_style: IndentStyle::Tab,
        ..width(80)
    };
    let printed = print(options, |f| {
        open(f, Container::Group);
        open(f, Container::Indent);
        write::lit(f, "a");
        write::hardline(f);
        write::lit(f, "b");
        close(f, Container::Indent);
        write::line(f);
        close(f, Container::Group);
    });
    assert_eq!(printed, "a\n\tb\n");
}

#[test]
fn text_parts_is_the_text_of_its_parts_joined() {
    let printed = print(width(80), |f| {
        write::text_parts(f, ["</", "div", ">"]);
        write::text_parts(f, []);
    });
    assert_eq!(printed, "</div>");
}

#[test]
fn text_reads_a_carriage_return_line_feed_as_a_line_feed() {
    assert_eq!(print(width(80), |f| write::text(f, "a\r\nb")), "a\nb");
}

#[test]
fn literal_line_keeps_trailing_space_and_skips_indentation() {
    let printed = print(width(80), |f| {
        open(f, Container::Indent);
        write::lit(f, "a ");
        write::literalline(f);
        write::lit(f, "b");
        close(f, Container::Indent);
    });
    assert_eq!(printed, "a \nb");
}

#[test]
fn a_line_that_breaks_at_a_line_start_prints_an_empty_line_as_in_prettier() {
    for second in [write::softline::<DocumentContext>, write::line] {
        let printed = print(width(80), |f| {
            open(f, Container::Group);
            write::lit(f, "a");
            write::literalline(f);
            second(f);
            write::lit(f, "b");
            close(f, Container::Group);
        });
        assert_eq!(printed, "a\n\nb");
    }
}

#[test]
fn fill_packs_words() {
    let printed = print(width(20), |f| {
        open(f, Container::Fill);
        for i in 0..30 {
            if i > 0 {
                open(f, Container::Entry);
                write::line(f);
                close(f, Container::Entry);
            }
            open(f, Container::Entry);
            write::lit(f, "word");
            close(f, Container::Entry);
        }
        close(f, Container::Fill);
    });
    assert!(printed.lines().all(|l| l.len() <= 20), "{printed}");
    assert_eq!(printed.lines().next(), Some("word word word word"));
}

#[test]
fn fill_breaks_the_separator_after_content_holding_a_broken_group() {
    let printed = print(width(80), |f| {
        open(f, Container::Fill);
        open(f, Container::Entry);
        open(f, Container::Group);
        write::lit(f, "a");
        write::line(f);
        write::lit(f, "b");
        write::break_parent(f);
        close(f, Container::Group);
        close(f, Container::Entry);
        open(f, Container::Entry);
        write::line(f);
        close(f, Container::Entry);
        open(f, Container::Entry);
        write::lit(f, "c");
        close(f, Container::Entry);
        close(f, Container::Fill);
    });
    assert_eq!(printed, "a\nb\nc");
}

#[test]
fn if_break_follows_a_named_group() {
    let printed = print(width(80), |f| {
        let group = write::group_id(f);
        open(f, Container::NamedGroup(group));
        write::text(f, &"x".repeat(90));
        write::line(f);
        close(f, Container::NamedGroup(group));
        write::if_break(
            f,
            group,
            |f| write::lit(f, "broken"),
            |f| write::lit(f, "flat"),
        );
    });
    assert!(printed.ends_with("\nbroken"), "{printed}");
}

#[test]
fn what_is_taken_back_prints_where_it_is_written_again() {
    let printed = print(width(80), |f| {
        write::lit(f, "a");
        let start = f.elements().len();
        write::lit(f, "b");
        let b = write::taken(f, start);
        write::lit(f, "c");
        f.write_element(b);
    });
    assert_eq!(printed, "acb");
}
