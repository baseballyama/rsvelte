use rsvelte_svelte_semantic::renderer::Renderer;

use super::{ExperimentalAsync, parse, parse_vite};

/// `kit.files.routes`, `kit: {}` for a `kit` without it, or `none` without a static `kit`.
fn routes(source: &str) -> String {
    let config = parse(source).expect("the configuration parses");
    match config.kit {
        Some(kit) => kit.files.routes.unwrap_or_else(|| "kit: {}".to_owned()),
        None => "none".to_owned(),
    }
}

#[test]
fn static_routes_are_read() {
    assert_eq!(
        routes("export default { kit: { files: { routes: 'src/pages' } } };"),
        "src/pages"
    );
    assert_eq!(
        routes(
            "const config = { kit: { files: { routes: 'a', 'routes': 'b' } } }; export default \
                config;"
        ),
        "b"
    );
    assert_eq!(
        routes("const files = { routes: 'x' }; export default { kit: { ...{ files } } };"),
        "x"
    );
    assert_eq!(
        routes("const { a: r = 'y' } = {}; export default { kit: { files: { routes: r } } };"),
        "y"
    );
}

/// `getStatic` gives up on the whole object, so `kit.files` is dropped and `kit` is `{}`.
#[test]
fn files_with_code_in_them_are_dropped() {
    assert_eq!(
        routes("export default { kit: { files: { routes: 'a', lib: process.env.LIB } } };"),
        "kit: {}"
    );
    assert_eq!(
        routes("let r = 'a'; export default { kit: { files: { routes: r } } };"),
        "kit: {}"
    );
}

#[test]
fn a_kit_that_is_not_an_object_literal_is_not_read() {
    assert_eq!(routes("export default { kit: makeKit() };"), "none");
    assert_eq!(routes("export default function () {}"), "none");
    assert_eq!(routes("const a = b, b = a; export default a;"), "none");
    assert_eq!(routes("export const x = 1;"), "none");
    parse("export default {").expect_err("does not parse");
}

fn runes(source: &str) -> Option<bool> {
    parse(source).expect("the configuration parses").runes
}

#[test]
fn compiler_options_runes_is_read_when_static() {
    assert_eq!(
        runes("export default { compilerOptions: { runes: true } };"),
        Some(true)
    );
    assert_eq!(
        runes("const r = 0; export default { compilerOptions: { runes: r } };"),
        Some(false)
    );
    assert_eq!(
        runes("export default { compilerOptions: { runes: 'yes' } };"),
        Some(true)
    );
    assert_eq!(
        runes("export default { compilerOptions: { runes: null } };"),
        None
    );
    assert_eq!(
        runes("export default { compilerOptions: { runes: () => true } };"),
        None
    );
    assert_eq!(runes("export default { compilerOptions: options };"), None);
    assert_eq!(runes("export default {};"), None);
}

/// What `compilerOptions.experimental.async: <value>` reads as.
fn experimental_async(value: &str) -> ExperimentalAsync {
    let config = parse(&format!(
        "const config = {{ compilerOptions: {{ experimental: {{ async: {value} }} }} }}; \
         export default config;"
    ))
    .expect("the configuration parses");
    config.experimental_async
}

/// `ESLint` 10.14.0 + eslint-plugin-svelte 3.23.1 with `svelteConfig` set to each value: `true`
/// compiles with async, `false` and `undefined` without, and any other value fails at 1:1 with
/// `options_invalid_value`.
#[test]
fn compiler_options_experimental_async_must_be_a_boolean() {
    assert_eq!(experimental_async("true"), ExperimentalAsync::On);
    assert_eq!(experimental_async("false"), ExperimentalAsync::Off);
    assert_eq!(experimental_async("undefined"), ExperimentalAsync::Off);
    for invalid in ["1", "0", "'yes'", "null", "{}"] {
        assert_eq!(
            experimental_async(invalid),
            ExperimentalAsync::Invalid,
            "{invalid}"
        );
    }
    assert_eq!(
        experimental_async("process.env.ASYNC"),
        ExperimentalAsync::Off
    );
    let unset = |source: &str| {
        let config = parse(source).expect("the configuration parses");
        config.experimental_async
    };
    assert_eq!(
        unset("export default { compilerOptions: { experimental: makeExperimental() } };"),
        ExperimentalAsync::Off
    );
    assert_eq!(
        unset("export default { compilerOptions: { runes: true } };"),
        ExperimentalAsync::Off
    );
}

/// A number names a property as JavaScript's `ToString` prints it; the values are Node's.
#[test]
fn a_numeric_key_is_named_as_javascript_prints_it() {
    let read = |pattern: &str, object: &str| {
        routes(&format!(
            "const {{ {pattern}: r }} = {object}; export default {{ kit: {{ files: {{ routes: r \
             }} }} }};"
        ))
    };
    assert_eq!(read("1e21", "{ '1e+21': 'z' }"), "z");
    assert_eq!(read("1e-7", "{ '1e-7': 'y' }"), "y");
    assert_eq!(read("'1e+21'", "{ [1e21]: 'w' }"), "w");
}

/// `runes` of a `vite.config.ts` in `source`, over a `svelte.config.js` that sets it `false`, or
/// `no options` when the file gives no plugin options.
fn vite_runes(source: &str) -> &'static str {
    let svelte_config = "export default { compilerOptions: { runes: false } };";
    let config = parse_vite(
        std::path::Path::new("vite.config.ts"),
        source,
        Some((std::path::Path::new("svelte.config.js"), svelte_config)),
    );
    match config.map(|config| config.runes) {
        None => "no options",
        Some(None) => "unset",
        Some(Some(true)) => "true",
        Some(Some(false)) => "false",
    }
}

const KIT: &str = "import { sveltekit } from '@sveltejs/kit/vite';\n";

#[test]
fn a_plugin_argument_in_vite_config_is_read_over_svelte_config() {
    let read = |config: &str| vite_runes(&format!("{KIT}{config}"));
    let on = "true";
    assert_eq!(
        read("export default { plugins: [sveltekit({ compilerOptions: { runes: true } })] };"),
        on
    );
    assert_eq!(
        read(
            "import { defineConfig } from 'vite';\nexport default defineConfig({ plugins: \
             [other(), [sveltekit({ compilerOptions: { runes: true } })]] });"
        ),
        on
    );
    assert_eq!(
        read(
            "const options = { compilerOptions: { runes: true } };\nconst config = { plugins: \
             [...[sveltekit(options)]] } satisfies object;\nexport default config;"
        ),
        "no options",
        "a `satisfies` is code, as everywhere in the reader"
    );
    assert_eq!(
        read(
            "const options = { compilerOptions: { runes: true } };\nconst config = { plugins: \
             [...[sveltekit(options)]] };\nexport default config;"
        ),
        on
    );
    // Unset in the argument, `runes` is the `svelte.config.js`'s.
    assert_eq!(
        read("export default { plugins: [sveltekit({ compilerOptions: {} })] };"),
        "false"
    );
    assert_eq!(
        vite_runes(
            "import { sveltekit as kit } from '@sveltejs/kit/vite';\nimport { svelte } from \
             '@sveltejs/vite-plugin-svelte';\nexport default { plugins: [svelte({ compilerOptions: \
             { runes: false } }), kit({ compilerOptions: { runes: true } })] };"
        ),
        on,
        "the SvelteKit plugin's options win, wherever it is"
    );
}

#[test]
fn vite_config_without_a_known_plugin_argument_gives_no_options() {
    let none = |source: &str| assert_eq!(vite_runes(source), "no options", "{source}");
    none(&format!(
        "{KIT}export default {{ plugins: [sveltekit()] }};"
    ));
    none(&format!(
        "{KIT}export default {{ plugins: [sveltekit(makeOptions())] }};"
    ));
    none(&format!(
        "{KIT}export default defineConfig(() => ({{ plugins: [sveltekit({{}})] }}));"
    ));
    let plugins = "export default { plugins: [sveltekit({ compilerOptions: { runes: true } })] };";
    none(&format!("function sveltekit(o) {{ return o; }}\n{plugins}"));
    none(&format!(
        "import {{ sveltekit }} from 'elsewhere';\n{plugins}"
    ));
    none("export default {");
}

#[test]
fn a_directory_without_a_config_file_has_none() {
    assert!(super::in_directory(std::path::Path::new("/d"), |_| None).is_none());
}

#[test]
fn a_vite_config_without_plugin_options_falls_back_to_the_svelte_config() {
    let config = super::in_directory(std::path::Path::new("/d"), |file| {
        match file.file_name()?.to_str()? {
            "vite.config.js" => Some("export default { plugins: [] };".to_owned()),
            "svelte.config.cjs" => {
                Some("export default { compilerOptions: { runes: true } };".to_owned())
            }
            _ => None,
        }
    });
    assert_eq!(
        config.and_then(Result::ok).and_then(|c| c.runes),
        Some(true)
    );
}

#[test]
fn a_svelte_config_that_does_not_parse_names_its_file() {
    let config = super::in_directory(std::path::Path::new("/d"), |file| {
        (file.file_name()? == "svelte.config.js").then(|| "export default {".to_owned())
    });
    let error = config.expect("a config file").expect_err("does not parse");
    assert!(error.contains("svelte.config.js"), "{error}");
}

#[test]
fn a_preprocessor_that_transpiles_typescript_is_known_by_its_import() {
    let vite = "import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';";
    let svelte = "import { sveltePreprocess as pre } from 'svelte-preprocess';";
    for (imports, preprocess, expected) in [
        (vite, "vitePreprocess({ script: true })", true),
        (vite, "[vitePreprocess({ script: true })]", true),
        (vite, "vitePreprocess()", false),
        (vite, "vitePreprocess({ script: false })", false),
        (vite, "vitePreprocess({ script: 1 })", false),
        ("", "vitePreprocess({ script: true })", false),
        (svelte, "pre()", true),
        (svelte, "[{ name: 'x' }, pre({ postcss: true })]", true),
        (svelte, "pre({ typescript: false })", false),
        ("import pre from 'svelte-preprocess';", "pre()", true),
        ("import pre from 'mdsvex';", "pre()", false),
    ] {
        let direct = format!("{imports}\nexport default {{ preprocess: {preprocess} }};");
        let named = format!(
            "{imports}\nconst preprocess = {preprocess};\nconst config = {{ preprocess }};\n\
             export default config;"
        );
        let spread = format!(
            "{imports}\nconst one = {preprocess};\nconst all = [one];\n\
             export default {{ preprocess: [...all] }};"
        );
        for source in [direct, named, spread] {
            let config = parse(&source).expect("the file parses");
            assert_eq!(config.transpiles_typescript, expected, "{source}");
        }
    }
}

#[test]
fn a_vite_config_configures_svelte_only_where_it_may_have_a_svelte_plugin() {
    for (source, configured) in [
        ("export default { plugins: [] };", false),
        (
            "import a from 'a'; export default { plugins: [a()] };",
            false,
        ),
        (
            "import { svelte } from '@sveltejs/vite-plugin-svelte';\n\
             export default make(svelte());",
            true,
        ),
        (
            "import { a } from './a.js'; export default { plugins: [a] };",
            true,
        ),
        (
            "export default { plugins: [(await import('a')).b()] };",
            true,
        ),
    ] {
        let config = super::in_directory(std::path::Path::new("/d"), |file| {
            (file.file_name()? == "vite.config.js").then(|| source.to_owned())
        });
        assert_eq!(config.is_some(), configured, "{source}");
    }
}

#[test]
fn a_svelte_config_may_be_typescript() {
    let source = "import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';\n\
                  const preprocess: unknown = vitePreprocess({ script: true });\n\
                  export default { preprocess };";
    for name in ["svelte.config.ts", "svelte.config.mts"] {
        let config = super::in_directory(std::path::Path::new("/d"), |file| {
            (file.file_name()? == name).then(|| source.to_owned())
        });
        let config = config.expect("a config file").expect("it parses");
        assert!(config.transpiles_typescript, "{name}");
    }
}

/// The renderer `compilerOptions.experimental: <value>` sets.
fn renderer(experimental: &str) -> Option<Result<Renderer, String>> {
    let config = parse(&format!(
        "export default {{ compilerOptions: {{ experimental: {experimental} }} }};"
    ));
    config.expect("the configuration parses").renderer
}

#[test]
fn compiler_options_experimental_custom_renderer_is_read_without_running_it() {
    let module = |module: &str| Some(Ok(Renderer::Enabled(Some(module.to_owned()))));
    let enabled = Some(Ok(Renderer::Enabled(None)));
    assert_eq!(renderer("{ customRenderer: 'three' }"), module("three"));
    assert_eq!(renderer("{ customRenderer: '.three' }"), module(".three"));
    assert_eq!(renderer("{ customRenderer: true }"), enabled);
    // What code gives is unknown, but it turns the option on.
    assert_eq!(renderer("{ customRenderer: () => 'three' }"), enabled);
    assert_eq!(renderer("{ customRenderer() { return null } }"), enabled);
    assert_eq!(renderer("{ customRenderer: process.env.THREE }"), enabled);
    for unset in [
        "{}",
        "{ customRenderer: undefined }",
        "{ ...others }",
        "options()",
    ] {
        assert_eq!(renderer(unset), None, "{unset}");
    }
    for invalid in ["false", "null", "1", "{}", "'./three.js'", "'..'"] {
        let renderer = renderer(&format!("{{ customRenderer: {invalid} }}"));
        assert!(matches!(renderer, Some(Err(_))), "{invalid}");
    }
}
