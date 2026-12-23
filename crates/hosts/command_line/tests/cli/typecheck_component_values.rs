//! `rsvelte typecheck` of a component tag whose value is no component.

use crate::typecheck::Native;
use crate::typecheck_events::check;

/// A value that is no component is one TS2345 at the tag, with svelte-check's note, against
/// svelte2tsx's constraint, which TypeScript 7 prints in another order. `null`, `undefined` or a
/// function that returns no object constructs `never`: TS2351 at the tag name's last character, or
/// after the expression of `<svelte:component this>`. svelte-check 4.7.8 reports these lines.
#[test]
fn typecheck_reports_a_value_that_is_no_component_at_its_tag() {
    let tsconfig = (
        "tsconfig.json",
        r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"target":"esnext","types":[],"skipLibCheck":true,"allowJs":true,"checkJs":true},
"include":["src"]}"#,
    );
    let cells = [
        ("Five", "5", "<P foo={1} />"),
        ("Null", "null", "<P />"),
        ("Undefined", "undefined", "<P>x</P>"),
        ("Dynamic", "5", "<svelte:component this={P} foo={1} />"),
        ("Number", "Number(5)", "<P />"),
        (
            "DynamicNumber",
            "Number(5)",
            "<svelte:component this={P} />",
        ),
        ("DynamicNull", "null", "<svelte:component this={P} />"),
        ("Function", "() => 1", "<P />"),
        (
            "DynamicFunction",
            "() => 1",
            "<svelte:component this={P} />",
        ),
        ("Member", "{ x: null }", "<P.x />"),
    ];
    let mut sources = vec![(
        "src/Real.svelte".to_owned(),
        "<script lang=\"ts\">\n\tlet { foo }: { foo?: number } = $props();\n</script>\n\n{foo}\n"
            .to_owned(),
    )];
    for (lang, suffix) in [(" lang=\"ts\"", "TS"), ("", "JS")] {
        for (name, value, tag) in cells {
            sources.push((
                format!("src/{name}{suffix}.svelte"),
                format!("<script{lang}>\n\tconst P = {value};\n</script>\n\n{tag}\n"),
            ));
        }
        sources.push((
            format!("src/Real{suffix}.svelte"),
            format!(
                "<script{lang}>\n\timport P from './Real.svelte';\n</script>\n\n<P foo={{1}} />\n"
            ),
        ));
    }
    let mut files = vec![tsconfig];
    files.extend(
        sources
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str())),
    );
    let report = check(&files);
    let mut lines: Vec<_> = report
        .lines()
        .skip_while(|l| !l.starts_with("src"))
        .take_while(|l| !l.starts_with("Found"))
        .collect();
    while lines.last() == Some(&"") {
        lines.pop();
    }
    assert_eq!(
        lines,
        expected().iter().map(|l| l.native()).collect::<Vec<_>>()
    );
}

/// The lines svelte-check 4.7.8 reports for the cells of
/// `typecheck_reports_a_value_that_is_no_component_at_its_tag`, in its order.
fn expected() -> Vec<String> {
    let constraint = "'Component<any, any, any> | ConstructorOfATypedSvelteComponent | null | \
                      undefined'";
    let not_a_component = |at: &str, value: &str| {
        vec![
            format!(
                "src/{at}: error TS2345: Argument of type '{value}' is not assignable to parameter \
                 of type {constraint}."
            ),
            String::new(),
            "Possible causes:".to_owned(),
            "- You use the instance type of a component where you should use the constructor type"
                .to_owned(),
            "- Type definitions are missing for this Svelte Component. ".to_owned(),
        ]
    };
    let never = |at: &str| {
        vec![
            format!("src/{at}: error TS2351: This expression is not constructable."),
            "  Type 'never' has no construct signatures.".to_owned(),
        ]
    };
    let dynamic = |name: &str, lines: Vec<String>| {
        let mut deprecated = vec![
            format!(
                "src/{name}.svelte(5,1): warning svelte_component_deprecated: \
                 `<svelte:component>` is deprecated — components are dynamic by default in runes \
                 mode"
            ),
            "https://svelte.dev/e/svelte_component_deprecated".to_owned(),
        ];
        deprecated.extend(lines);
        deprecated
    };
    let mut expected = Vec::new();
    for suffix in ["JS", "TS"] {
        expected.extend([
            dynamic(
                &format!("Dynamic{suffix}"),
                not_a_component(&format!("Dynamic{suffix}.svelte(5,25)"), "5"),
            ),
            dynamic(
                &format!("DynamicNumber{suffix}"),
                not_a_component(&format!("DynamicNumber{suffix}.svelte(5,25)"), "number"),
            ),
            not_a_component(&format!("Five{suffix}.svelte(5,2)"), "5"),
            not_a_component(&format!("Number{suffix}.svelte(5,2)"), "number"),
            never(&format!("Null{suffix}.svelte(5,2)")),
            never(&format!("Undefined{suffix}.svelte(5,2)")),
            dynamic(
                &format!("DynamicNull{suffix}"),
                never(&format!("DynamicNull{suffix}.svelte(5,26)")),
            ),
            never(&format!("Function{suffix}.svelte(5,2)")),
            dynamic(
                &format!("DynamicFunction{suffix}"),
                never(&format!("DynamicFunction{suffix}.svelte(5,26)")),
            ),
            never(&format!("Member{suffix}.svelte(5,4)")),
        ]);
    }
    expected.sort();
    expected.concat()
}

/// svelte-check 4.7.8 reports the TS2351 of `<P.𝒜 />` at column 5, the second UTF-16 unit of `𝒜`,
/// which is no character position. rsvelte reports it at column 4, the start of `𝒜`.
#[test]
fn typecheck_reports_a_tag_that_ends_in_an_astral_character_at_its_start() {
    let report = check(&[(
        "src/App.svelte",
        "<script lang=\"ts\">\n\tconst P = { \u{1d49c}: null };\n</script>\n\n<P.\u{1d49c} />\n",
    )]);
    assert_eq!(
        report,
        "src/App.svelte(5,4): error TS2351: This expression is not constructable.\n  \
         Type 'never' has no construct signatures.\n\nFound 1 error in 1 file.\n"
            .native()
    );
}

/// A value with a generic construct signature beside a call, as `@tanstack/svelte-form`'s field
/// component has, infers its generics from the props it constructs with, so a snippet's parameter
/// is typed. svelte-check 4.7.8 reports this one line.
#[test]
fn typecheck_infers_the_generics_of_a_class_component_from_its_props() {
    let types = "import type { ComponentConstructorOptions, Snippet, SvelteComponent }\n\
        from 'svelte';\n\
        type Props<T> = { items: T[]; children: Snippet<[T]> };\n\
        export type FnAndClass = (<T>(internal: any, props: Props<T>) => {}) &\n\
        \t(new <T>(opts: ComponentConstructorOptions<Props<T>>) => SvelteComponent);\n\
        export declare const ui: { FnAndClass: FnAndClass };\n";
    let component = "<script lang=\"ts\">\n\timport { ui } from \"./types\";\n\
        \tconst List = ui.FnAndClass;\n</script>\n<ui.FnAndClass items={[1, 2]}>\n\
        \t{#snippet children(item)}{item.toFixed(1)}{/snippet}\n</ui.FnAndClass>\n\
        <List items={[\"a\"]}>\n\t{#snippet children(item)}{item.toFixed(1)}{/snippet}\n</List>\n";
    let report = check(&[("src/types.ts", types), ("src/Use.svelte", component)]);
    let oracle = "src/Use.svelte(9,33): error TS2551: Property 'toFixed' does not exist on type \
        'string'. Did you mean 'fixed'?"
        .native();
    assert_eq!(report.lines().next(), Some(oracle.as_str()), "{report}");
    assert!(!report.contains("TS7006"), "{report}");
}

/// `bind:this` on a component assigns svelte2tsx's instance, a `SvelteComponent` with the
/// component's exports and bindings: it fits a `SvelteComponent` variable, one that adds an export,
/// and the exports alone, and not one that adds a member the component lacks. svelte-check 4.7.8
/// reports only that one.
#[test]
fn typecheck_binds_a_component_instance_as_a_svelte_component() {
    let plain = "<script lang=\"ts\">\n\tconst { value = \"\" }: { value?: string } = $props();\n\
                 </script>\n\n<input {value} />\n";
    let input = "<script lang=\"ts\">\n\tconst { value = \"\" }: { value?: string } = $props();\n\
                 \texport function focus() {}\n</script>\n\n<input {value} />\n";
    let binds = "<script lang=\"ts\">\n\timport type { SvelteComponent } from 'svelte';\n\
        \timport Plain from './Plain.svelte';\n\timport Input from './Input.svelte';\n\
        \tlet plain: SvelteComponent | undefined = $state(undefined);\n\
        \tlet input: (SvelteComponent & { focus(): void }) | undefined = $state(undefined);\n\
        \tlet wrong: (SvelteComponent & { blur(): void }) | undefined = $state(undefined);\n\
        \tlet exports: ReturnType<typeof Input> | undefined = $state(undefined);\n\
        \t$effect(() => { void plain; void input; void wrong; void exports; });\n</script>\n\n\
        <Plain value=\"a\" bind:this={plain} />\n<Input value=\"a\" bind:this={input} />\n\
        <Input value=\"a\" bind:this={wrong} />\n<Input value=\"a\" bind:this={exports} />\n";
    let report = check(&[
        ("src/Plain.svelte", plain),
        ("src/Input.svelte", input),
        ("src/A.svelte", binds),
    ]);
    let instance = "SvelteComponent<$$ComponentProps, unknown, unknown> & { focus: () => void; } & \
                    { $$bindings: \"\"; }";
    assert_eq!(
        report,
        format!(
            "src/A.svelte(14,29): error TS2322: Type '{instance}' is not assignable to type \
             '(SvelteComponent<Record<string, any>, any, any> & {{ blur(): void; }}) | \
             undefined'.\n  Type '{instance}' is not assignable to type \
             'SvelteComponent<Record<string, any>, any, any> & {{ blur(): void; }}'.\n    \
             Property 'blur' is missing in type '{instance}' but required in type \
             '{{ blur(): void; }}'.\n\nFound 1 error in 1 file.\n"
        )
        .native()
    );
}
