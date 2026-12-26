use rsvelte_vue_semantic::compiler_syntax_tree::lower;
use rsvelte_vue_semantic::resolve::resolve;
use rsvelte_vue_syntax::parse::parse;

use super::project;

fn projected(source_text: &str) -> String {
    let component = parse(source_text).expect("parses");
    let lowered = lower(&component, source_text);
    let resolution = resolve(
        &component.javascript,
        component.program,
        None,
        lowered.as_ref(),
    );
    project(&component, source_text, &resolution)
        .expect("projects")
        .emitter
        .out
}

#[test]
fn exposed_names_follow_the_first_read_in_the_template_once_each() {
    let out = projected(
        "<script setup lang=\"ts\">\nconst a = 1;\nconst b = 2;\nconst unused = 3;\n</script>\n\
         <template><p>{{ b }} {{ a }} {{ b }}</p></template>\n",
    );
    assert!(
        out.contains("ShallowUnwrapRef<{\nb: typeof b;\na: typeof a;\n}>"),
        "{out}"
    );
}

#[test]
fn the_component_is_exported_as_upstream_exports_one_without_macros() {
    let out = projected(
        "<script setup lang=\"ts\">\nconst a = 1;\n</script>\n<template>{{ a }}</template>\n",
    );
    assert!(
        out.ends_with(
            "const __VLS_export = (await import('vue')).defineComponent({\n});\nexport default {} \
             as typeof __VLS_export;\n"
        ),
        "{out}"
    );
}

#[test]
fn a_component_upstream_exports_otherwise_is_not_projected() {
    for (script, what) in [
        (
            "defineEmits<{ a: [] }>();",
            "defineEmits in a type-checked component",
        ),
        (
            "defineExpose({ x: 1 });",
            "defineExpose in a type-checked component",
        ),
        (
            "const m = defineModel<string>();",
            "defineModel in a type-checked component",
        ),
        (
            "defineSlots<{ default(): any }>();",
            "defineSlots in a type-checked component",
        ),
    ] {
        let source_text = format!("<script setup lang=\"ts\">\n{script}\n</script>\n");
        assert_eq!(refused(&source_text), what, "{script}");
    }
    assert_eq!(
        refused("<script setup lang=\"ts\" generic=\"T\">\nconst a = 1 as T;\n</script>\n"),
        "a generic component"
    );
}

fn refused(source_text: &str) -> &'static str {
    let component = parse(source_text).expect("parses");
    let lowered = lower(&component, source_text);
    let resolution = resolve(
        &component.javascript,
        component.program,
        None,
        lowered.as_ref(),
    );
    project(&component, source_text, &resolution)
        .expect_err("refuses")
        .what
}

#[test]
fn a_javascript_component_writes_its_types_in_jsdoc_comments() {
    let out = projected(
        "<script setup>\nconst items = [1];\n</script>\n\
         <template><p v-for=\"i in items\">{{ i }}</p></template>\n",
    );
    for written in [
        "const { defineProps, defineSlots, defineEmits, defineExpose, defineModel, defineOptions, \
         withDefaults, } = /** @type {typeof import('vue')} */ ({});\n",
        "/** @typedef {import('vue').ShallowUnwrapRef<{\nitems: typeof items;\n}>} \
         __VLS_SetupExposed */\n",
        "...{} as",
        "var __VLS_intrinsics = /** @type {import('vue/jsx-runtime').JSX.IntrinsicElements} */ \
         ({});\n",
        "for (const [i] of __VLS_vFor(__VLS_nonNull((__VLS_ctx.items)))) {\n",
        "export default /** @type {__rsvelte_check_options extends { untypedJavaScript: true } ? \
         any : typeof __VLS_export} */ ({});\n",
    ] {
        assert_eq!(
            out.contains(written),
            written != "...{} as",
            "{written}\n---\n{out}"
        );
    }
}
