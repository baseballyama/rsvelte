use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::source::document::Document;

/// Whether the variable of the write marked `«` in `text` is read outside its script.
fn read(text: &str) -> bool {
    let write = text.find('«').expect("a mark");
    let document = Document::new("a.svelte".to_owned(), text.replace('«', "")).expect("a document");
    let mut registry = Registry::new();
    crate::register_artifacts(&mut registry);
    let context = DocumentContext::new(&document, registry.artifacts());
    let write = u32::try_from(write).expect("a short text");
    super::read_outside_script(&context, &[write]).contains(&write)
}

#[test]
fn markup_reads_a_variable_of_the_script() {
    assert!(read("<script>let a = 1; «a = 2;</script>{a}"));
    assert!(read("<script>let «a = 1;</script><p title={a}></p>"));
    assert!(read(
        "<script>let a = 1; «a = 2;</script><input bind:value={a} />"
    ));
    assert!(read(
        "<script>let a = 1; «a = 2;</script>{#each a as b}{b}{/each}"
    ));
}

#[test]
fn a_read_in_the_same_script_does_not_count() {
    assert!(!read("<script>let a = 1; f(a); «a = 2;</script><p>a</p>"));
}

#[test]
fn a_write_in_the_markup_is_no_read() {
    assert!(!read(
        "<script>let a = 1; f(a); «a = 2;</script><p onclick={() => { a = 3; }}></p>"
    ));
}

#[test]
fn another_variable_of_the_same_name_does_not_count() {
    assert!(!read(
        "<script>function f(a) { g(a); «a = 2; }</script>{#snippet s(a)}{a}{/snippet}"
    ));
}

#[test]
fn the_other_script_reads_a_module_variable() {
    assert!(read(
        "<script module>let a = 1; «a = 2;</script><script>f(a);</script>"
    ));
}

#[test]
fn a_store_subscription_reads_the_store() {
    assert!(read("<script>let a = f(); «a = f();</script>{$a}"));
    assert!(read("<script>let a = f(); «a = f(); g($a);</script>"));
}

#[test]
fn the_parent_reads_a_bindable_prop() {
    assert!(read(
        "<script>let { a = $bindable() } = $props(); f(a); «a = 2;</script>"
    ));
    assert!(!read(
        "<script>let { a } = $props(); f(a); «a = 2;</script>"
    ));
}
