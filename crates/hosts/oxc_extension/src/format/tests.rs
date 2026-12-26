use std::path::Path;

use oxc_formatter::{JsFormatOptions, JsdocOptions, SortImportsOptions};
use oxfmt::oxfmtrc::FormatConfig;

use super::*;

fn format_with(
    source_text: &str,
    config: &FormatConfig,
    javascript: &JsFormatOptions,
) -> Result<String, String> {
    let file = HostedFile {
        path: Path::new("App.svelte"),
        config,
        javascript,
    };
    Svelte(WithoutTailwind).format(source_text, &file)
}

fn format(source_text: &str) -> Result<String, String> {
    format_with(
        source_text,
        &FormatConfig::default(),
        &JsFormatOptions::default(),
    )
}

#[test]
fn the_print_width_is_oxfmts() {
    // 97 columns: within oxfmt's default width, beyond Prettier's.
    let source = &format!("<p>{{{}}}</p>\n", ["aaaaaaaaaa"; 7].join(" + "));
    assert_eq!(format(source).unwrap(), *source);
    let narrow = JsFormatOptions {
        line_width: 80.try_into().unwrap(),
        ..JsFormatOptions::default()
    };
    let wrapped = format_with(source, &FormatConfig::default(), &narrow).unwrap();
    assert_ne!(wrapped, *source);
}

#[test]
fn a_value_the_svelte_formatter_does_not_print_is_an_error() {
    let config = FormatConfig {
        experimental_ternaries: Some(true),
        ..FormatConfig::default()
    };
    let error = format_with("<p>a</p>\n", &config, &JsFormatOptions::default()).unwrap_err();
    assert!(error.contains("`experimentalTernaries`"), "{error}");
}

#[test]
fn the_scripts_take_oxfmts_import_sorting_and_jsdoc() {
    let source = "\
<script>
import z from \"z\";
import a from \"a\";
/**
 * @param {string} x   the x
 */
function f(x) {}
</script>

<p>{f(\"a\")}</p>
";
    let javascript = JsFormatOptions {
        sort_imports: Some(SortImportsOptions::default()),
        jsdoc: Some(JsdocOptions::default()),
        ..JsFormatOptions::default()
    };
    let formatted = format_with(source, &FormatConfig::default(), &javascript).unwrap();
    assert_eq!(
        formatted,
        "\
<script>
  import a from \"a\";
  import z from \"z\";
  /** @param {string} x The x */
  function f(x) {}
</script>

<p>{f(\"a\")}</p>
"
    );
    let unsorted = format(source).unwrap();
    assert!(
        unsorted.contains("import z from \"z\";\n  import a"),
        "{unsorted}"
    );
}

#[test]
fn an_error_is_at_the_line_and_the_column_an_editor_shows() {
    let error = format("<p>\n日本語 {#if}</p>\n").unwrap_err();
    assert!(error.ends_with("(2:9)"), "{error}");
}

#[test]
fn deeply_nested_text_formats_on_a_small_stack() {
    let depth = 5_000;
    let source = format!(
        "<script>\nlet a = {}{};\n</script>\n",
        "[".repeat(depth),
        "]".repeat(depth)
    );
    let worker = std::thread::Builder::new().stack_size(2 << 20);
    let formatted = worker
        .spawn(move || format(&source).map(|_| ()))
        .unwrap()
        .join();
    assert!(formatted.is_ok(), "the formatter overflowed the stack");
}

#[test]
fn sorting_tailwind_classes_without_tailwind_is_an_error() {
    let options = serde_json::json!({ "sortTailwindcss": {} });
    for (name, text) in [
        ("a.svelte", "<p class=\"p-1 m-1\"></p>\n"),
        ("a.jsx", "<p className=\"p-1 m-1\" />;\n"),
    ] {
        let errors = oxfmt::document::format_with_options(
            Path::new(name),
            text,
            options.clone(),
            Path::new("/"),
            hosts(WithoutTailwind),
        )
        .unwrap_err();
        assert!(errors[0].message.contains(WITHOUT_TAILWIND), "{errors:?}");
    }
}
