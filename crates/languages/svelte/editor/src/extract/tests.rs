use super::*;

fn extracted(text: &str, selected: &str, path: &str) -> Option<Extraction> {
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let start = text.find(selected)? as u32;
    extract(
        &component,
        text,
        Path::new("/app/src/routes"),
        Span::new(start, start + selected.len() as u32),
        path,
        "<script lang=\"ts\">",
    )
}

#[test]
fn the_new_component_takes_the_markup_and_copies_of_the_scripts_and_the_style_sheet() {
    let text = concat!(
        "<script>\n\timport A from './A.svelte';\n",
        "\timport { b } from '../b';\n\timport 'x';\n</script>\n\n",
        "<main>\n\t<A />\n\t<p>{b}</p>\n</main>\n\n",
        "<style>\n\t@import './theme.css';\n\tp { color: red; }\n</style>\n",
    );
    let extraction = extracted(text, "<p>{b}</p>", "parts/Paragraph").expect("extracts");
    assert_eq!(extraction.path, "./parts/Paragraph.svelte");
    assert_eq!(
        extraction.file,
        Path::new("/app/src/routes/parts/Paragraph.svelte")
    );
    assert_eq!(extraction.element, "<Paragraph></Paragraph>");
    assert_eq!(
        extraction.import,
        (
            8,
            "\n  import Paragraph from './parts/Paragraph.svelte';\n".to_owned()
        )
    );
    assert_eq!(
        extraction.text,
        concat!(
            "<script>\n\timport A from '../A.svelte';\n",
            "\timport { b } from '../../b';\n\timport 'x';\n</script>\n\n",
            "<p>{b}</p>\n\n",
            "<style>\n\t@import '../theme.css';\n\tp { color: red; }\n</style>\n\n",
        )
    );
}

#[test]
fn a_component_without_a_script_gets_one_for_the_import() {
    let extraction = extracted("<div>\n\t<p>a</p>\n</div>\n", "<p>a</p>", "").expect("extracts");
    assert_eq!(extraction.path, "./NewComponent.svelte");
    assert_eq!(
        extraction.import,
        (
            0,
            concat!(
                "<script lang=\"ts\">\n\n",
                "  import NewComponent from './NewComponent.svelte';\n</script>"
            )
            .to_owned()
        )
    );
    assert_eq!(extraction.text, "<p>a</p>\n\n");
}

#[test]
fn a_selection_inside_a_word_or_a_script_extracts_nothing() {
    let text = "<script>\n\tlet abc = 1;\n</script>\n<p>hello</p>\n";
    assert_eq!(extracted(text, "ell", "X"), None);
    assert_eq!(extracted(text, "let abc", "X"), None);
    assert!(extracted(text, "<p>hello</p>", "X").is_some());
    assert!(extracted(text.trim_end(), "<p>hello</p>", "X").is_some());
}
