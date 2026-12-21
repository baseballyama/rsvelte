use oxc_allocator::Allocator;
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_parser::Parser;
use oxc_span::SourceType;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex};

use super::{Comments, emit_after, emit_with, print};

/// The generated offset of every token the printer maps, by an index of the printed text.
fn indexed(source: &str) -> (Vec<u32>, Vec<u32>) {
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, SourceType::mjs())
        .parse()
        .program;
    let emitter = emit_with(&program, Some(&LineIndex::new(source)), Comments::Attached);
    let printed = Codegen::new()
        .with_options(CodegenOptions {
            source_map_path: Some("source".into()),
            source_map_nodes_only: true,
            ..CodegenOptions::default()
        })
        .build(&program);
    let generated = LineIndex::with_breaks(&printed.code, LineBreaks::Ecmascript);
    let sources = LineIndex::with_breaks(source, LineBreaks::Ecmascript);
    let tokens: Vec<_> = printed.map.expect("a source map").get_tokens().collect();
    let expected = tokens
        .iter()
        .filter_map(|t| generated.offset(t.get_dst_line() + 1, t.get_dst_col()))
        .zip(tokens.iter())
        .map(|(g, t)| (g, sources.offset(t.get_src_line() + 1, t.get_src_col())))
        .collect::<Vec<_>>();
    assert!(expected.iter().all(|(_, s)| s.is_some()), "{expected:?}");
    let actual = emitter
        .mappings
        .iter()
        .map(|m| (m.generated, Some(m.source_text)))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected, "{:?}", printed.code);
    (
        actual.iter().map(|m| m.0).collect(),
        expected.iter().map(|m| m.0).collect(),
    )
}

#[test]
fn a_mapping_lands_where_an_index_of_both_texts_puts_it() {
    for source in [
        "let é = 'ü😀';\r\nconst t = `a\u{2028}b\r\nc`;\nf(é, t, `${é}x`);\n",
        "let a = 1;\rlet b = '\u{2029}';\u{2029}g(a, b);\n",
    ] {
        let (actual, _) = indexed(source);
        assert!(actual.len() > 5, "{actual:?}");
    }
}

#[test]
fn a_template_keeps_a_script_close_tag_as_written() {
    let source = "let a = `\\</script\\>`;\nlet b = '</script>';\n";
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, SourceType::mjs())
        .parse()
        .program;
    let printed = print(&program);
    assert!(printed.contains(r"`\</script\>`"), "{printed}");
    assert!(printed.contains("\"</script>\""), "{printed}");
}

#[test]
fn each_print_owns_exactly_its_output() {
    let allocator = Allocator::default();
    let parse = |source| {
        Parser::new(&allocator, source, SourceType::mjs())
            .parse()
            .program
    };
    let (long, short) = (parse("let a = [1, 2, 3, 4, 5, 6, 7, 8, 9];"), parse("a;"));
    let first = print(&long);
    let second = print(&short);
    assert_eq!(
        (first.as_str(), second.as_str()),
        (
            "let a = [\n\t1,\n\t2,\n\t3,\n\t4,\n\t5,\n\t6,\n\t7,\n\t8,\n\t9\n];\n",
            "a;\n"
        )
    );
    assert_eq!(second.capacity(), second.len());
}

#[test]
fn a_head_is_written_before_the_program_and_moves_every_mapping_past_it() {
    let source = "let a = 1;\nf(a);\n";
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, SourceType::mjs())
        .parse()
        .program;
    let lines = LineIndex::new(source);
    let bare = emit_with(&program, Some(&lines), Comments::Attached);
    let head = ["/* a", " */\n"];
    let headed = emit_after(&head, &program, Some(&lines), Comments::Attached);
    assert_eq!(headed.out, format!("/* a */\n{}", bare.out));
    assert!(!bare.mappings.is_empty());
    let moved = |e: &rsvelte_kernel::output::emitter::Emitter| -> Vec<(u32, u32)> {
        (e.mappings.iter())
            .map(|m| (m.generated, m.source_text))
            .collect()
    };
    let expected: Vec<_> = moved(&bare).into_iter().map(|(g, s)| (g + 8, s)).collect();
    assert_eq!(moved(&headed), expected);
    let unmapped = emit_after(&head, &program, None, Comments::Attached);
    assert_eq!(unmapped.out, headed.out);
}
