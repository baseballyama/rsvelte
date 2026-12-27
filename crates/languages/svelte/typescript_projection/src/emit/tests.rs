use super::*;

#[test]
fn a_component_is_named_from_its_file_as_svelte2tsx_names_it() {
    assert_eq!(
        default_export_name("src/lib/CitationTooltip.svelte"),
        "CitationTooltip__SvelteComponent_"
    );
    assert_eq!(
        default_export_name("src/routes/+page.svelte"),
        "Page__SvelteComponent_"
    );
    assert_eq!(
        default_export_name("src/lib/my-button_group.svelte"),
        "MyButtonGroup__SvelteComponent_"
    );
    assert_eq!(
        default_export_name("src/routes/[id].svelte"),
        "Id__SvelteComponent_"
    );
    assert_eq!(
        default_export_name("src/lib/Button.stories.svelte"),
        "Button__SvelteComponent_"
    );
    assert_eq!(
        default_export_name("src/lib/404.svelte"),
        "A4__SvelteComponent_"
    );
}

/// The instance names svelte2tsx 0.7.63 gives these tags, less `$$_` and the depth: it reads
/// `sanitizePropName` by UTF-16 code unit, so an astral character is two `_`.
#[test]
fn an_instance_is_named_by_the_tag_s_utf16_code_units_reversed() {
    for (tag, name) in [
        ("Leaf", "faeL"),
        ("ui.Card", "draC_iu"),
        ("\u{dc}b", "b_"),
        ("X.\u{1d49c}b", "b___X"),
    ] {
        assert_eq!(reversed_prop_name(tag).collect::<String>(), name, "{tag}");
    }
}

#[test]
fn an_editors_projection_marks_the_end_of_each_word_of_the_markup() {
    let source = "<p title={first}>{second}</p>\n<Third />\n";
    let component = rsvelte_svelte_syntax::parse::parse(source).expect("parses");
    let tree = crate::lower_alone(&component, source, "App.svelte").expect("lowers");
    let output = emit_for_editor(&tree, source, "/p/App.svelte");
    for word in ["first", "second", "Third"] {
        let copied = (output.out.find(word).expect("the word is copied") + word.len()) as u32;
        let original = (source.find(word).expect("the word") + word.len()) as u32;
        let point = |atom: &Atom| {
            (atom.generated, atom.original)
                == (Span::new(copied, copied), Span::new(original, original))
        };
        assert!(output.atoms.iter().any(point), "{word}");
    }
    // The checker finds a segment by its start, so no two may share one.
    let copies = output.mappings.iter().filter(|copy| copy.len > 0);
    let mut starts: Vec<u32> = (copies.map(|copy| copy.generated))
        .chain(output.atoms.iter().map(|atom| atom.generated.start_offset))
        .collect();
    starts.sort_unstable();
    assert!(starts.is_sorted_by(|a, b| a < b), "{starts:?}");
}
