use super::Filename;

#[test]
fn the_relative_name_has_forward_slashes_and_drops_a_root_it_starts_with() {
    // What `state.filename` is in svelte/compiler 5.63.0 after its `adjust`.
    for (written, root_dir, relative) in [
        ("/root/foo/index.svelte", None, "/root/foo/index.svelte"),
        ("/root/foo/index.svelte", Some("/root/foo"), "index.svelte"),
        ("/root/foo/index.svelte", Some("/root"), "foo/index.svelte"),
        ("/root/foo/index.svelte", Some("/root/"), "foo/index.svelte"),
        (
            "/root/foo/index.svelte",
            Some("/rootx"),
            "/root/foo/index.svelte",
        ),
        ("/root/foo/index.svelte", Some(""), "root/foo/index.svelte"),
        (
            "C:\\root\\foo\\App.svelte",
            Some("C:/root"),
            "foo/App.svelte",
        ),
        ("C:/root/foo/App.svelte", Some("C:\\root"), "foo/App.svelte"),
        ("src\\lib\\A.svelte", None, "src/lib/A.svelte"),
    ] {
        let filename = Filename::new(written, root_dir);
        assert_eq!(filename.relative(), relative, "{written} {root_dir:?}");
    }
}

#[test]
fn a_parse_error_names_the_file_before_the_root_is_dropped() {
    let filename = Filename::new("C:\\root\\App.svelte", Some("C:\\root"));
    assert_eq!(
        filename.reported(false).as_deref(),
        Some("C:/root/App.svelte")
    );
    assert_eq!(filename.reported(true).as_deref(), Some("App.svelte"));
    let unnamed = Filename::new(crate::UNKNOWN_FILENAME, None);
    assert_eq!(unnamed.reported(true), None);
    // The official compiler omits the name only while it is still the placeholder.
    let shortened = Filename::new(crate::UNKNOWN_FILENAME, Some("("));
    assert_eq!(shortened.reported(false), None);
    assert_eq!(shortened.reported(true).as_deref(), Some("unknown)"));
}
