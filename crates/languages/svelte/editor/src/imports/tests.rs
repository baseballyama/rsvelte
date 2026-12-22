use std::path::Path;

use super::*;

#[test]
fn relative_names_are_found_in_each_script_in_source_order() {
    let text = "<script module>\n\texport * from './all';\n</script>\n\
                <script lang=\"ts\">\n\timport A from './A.svelte';\n\
                \timport { x } from 'pkg';\n\texport { y } from '../y';\n\
                \tconst lazy = import('./lazy.js');\n\timport e from './\\u0065';\n</script>\n";
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let names: Vec<&str> = relative(&component, text)
        .iter()
        .map(|name| name.text)
        .collect();
    assert_eq!(names, ["./all", "./A.svelte", "../y", "./lazy.js"]);
    let first = &relative(&component, text)[0];
    assert_eq!(first.span.text(text), "./all");
}

fn renamed_as(written: &str, target: &str, importer: &str, moved: &str) -> Option<String> {
    renamed(
        written,
        Path::new(target),
        Path::new(importer),
        Path::new(moved),
    )
}

#[test]
fn a_name_keeps_how_it_is_written() {
    // With its extension, without it, and with `.js` for a `.ts` file.
    let cases = [
        (
            "./A.svelte",
            "/p/src/A.svelte",
            "/p/src",
            "/p/src/lib/B.svelte",
            "./lib/B.svelte",
        ),
        (
            "./math",
            "/p/src/math.ts",
            "/p/src",
            "/p/lib/sums.ts",
            "../lib/sums",
        ),
        (
            "./math.js",
            "/p/src/math.ts",
            "/p/src",
            "/p/src/sums.ts",
            "./sums.js",
        ),
        (
            "./types",
            "/p/src/types.d.ts",
            "/p/src",
            "/p/src/kinds.d.ts",
            "./kinds",
        ),
    ];
    for (written, target, importer, moved, expected) in cases {
        let actual = renamed_as(written, target, importer, moved);
        assert_eq!(actual.as_deref(), Some(expected), "{written}");
    }
}

#[test]
fn a_folder_name_stays_one_while_it_names_an_index() {
    let folder = renamed_as(
        "./lib",
        "/p/src/lib/index.ts",
        "/p/src",
        "/p/src/util/index.ts",
    );
    assert_eq!(folder.as_deref(), Some("./util"));
    let file = renamed_as(
        "./lib",
        "/p/src/lib/index.ts",
        "/p/src",
        "/p/src/lib/main.ts",
    );
    assert_eq!(file.as_deref(), Some("./lib/main"));
    let here = renamed_as(".", "/p/src/index.ts", "/p/src/a", "/p/src/index.ts");
    assert_eq!(here.as_deref(), Some(".."));
}

#[test]
fn a_moved_importer_names_the_same_file_from_its_new_folder() {
    let name = renamed_as(
        "./A.svelte",
        "/p/src/A.svelte",
        "/p/src/deep",
        "/p/src/A.svelte",
    );
    assert_eq!(name.as_deref(), Some("../A.svelte"));
}

#[test]
fn a_name_written_some_other_way_is_left_alone() {
    assert_eq!(
        renamed_as("./a.json?raw", "/p/a.json", "/p", "/p/b.json"),
        None
    );
}

#[test]
fn every_name_is_found_in_a_component_and_in_a_script() {
    let text = "<script>\n\timport A from '$lib/A.svelte';\n\timport b from './b';\n</script>\n";
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let names: Vec<&str> = (of_component(&component, text).iter())
        .map(|name| name.text)
        .collect();
    assert_eq!(names, ["$lib/A.svelte", "./b"]);
    let script = "export * from 'pkg';\nconst c = import('./c.js');\n";
    let allocator = oxc_allocator::Allocator::default();
    let parsed = oxc_parser::Parser::new(&allocator, script, oxc_span::SourceType::mjs()).parse();
    let names: Vec<&str> = (of_program(&parsed.program, script).iter())
        .map(|name| name.text)
        .collect();
    assert_eq!(names, ["pkg", "./c.js"]);
}
