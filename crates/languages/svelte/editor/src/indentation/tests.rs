use rsvelte_svelte_syntax::parse::parse_for_editor;

use super::*;

fn script_indentation(text: &str, offset: u32) -> Option<String> {
    let component = parse_for_editor(text).expect("a component");
    of_script(&component, text, offset).map(str::to_owned)
}

#[test]
fn a_script_is_indented_as_its_first_statement() {
    let spaces = "<script lang=\"ts\">\n  const x = 1;\n</script>\n\n<p>{x}</p>\n";
    // At the end of the start tag, where TypeScript adds the first import.
    assert_eq!(script_indentation(spaces, 18).as_deref(), Some("  "));
    let module = "<script module>\n\texport const y = 1;\n</script>\n";
    assert_eq!(script_indentation(module, 20).as_deref(), Some("\t"));
}

#[test]
fn no_indentation_outside_a_script_or_without_one() {
    let flat = "<script>\nconst x = 1;\n</script>\n<p>{x}</p>\n";
    assert_eq!(script_indentation(flat, 8), None);
    let empty = "<script>\n</script>\n";
    assert_eq!(script_indentation(empty, 8), None);
    let spaces = "<script>\n  const x = 1;\n</script>\n<p>{x}</p>\n";
    assert_eq!(script_indentation(spaces, 40), None);
}

#[test]
fn only_the_lines_an_insertion_starts_are_indented() {
    let added = "\nimport { a } from './a';\nimport { b } from './b';\n";
    assert_eq!(
        indented(added, false, "\t"),
        "\n\timport { a } from './a';\n\timport { b } from './b';\n"
    );
    assert_eq!(indented("x, ", false, "\t"), "x, ");
    assert_eq!(
        indented("import a from 'a';\n", true, "  "),
        "  import a from 'a';\n"
    );
    assert_eq!(
        indented("\timport a from 'a';\n", true, "  "),
        "\timport a from 'a';\n"
    );
}

#[test]
fn a_components_lines_are_indented_as_its_first_indented_line() {
    assert_eq!(of_lines("<ul>\n  \n  <li>\n    a\n  </li>\n</ul>\n"), "  ");
    assert_eq!(of_lines("<ul>\n\t<li />\n</ul>\n"), "\t");
    assert_eq!(of_lines("<p>a</p>\n"), "\t");
}
