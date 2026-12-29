use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_compile::render_plan::{Item, Text};
use rsvelte_svelte_compile::{CompileInput, RenderPlan, Target, lower};
use rsvelte_svelte_semantic::compiler_syntax_tree::{Children, CompilerSyntaxTree, NodeKind};

fn text(plan: &RenderPlan, children: Children, source: &str, tree: &CompilerSyntaxTree) -> String {
    plan.fragment(children)
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text { data, .. } => Some(data.get(source, tree)),
            Item::Node(_) | Item::Expression(_) | Item::Comment => None,
        })
        .collect()
}

fn element(tree: &CompilerSyntaxTree, source: &str, name: &str) -> Children {
    tree.elements()
        .find(|(_, element)| element.name.text(source) == name)
        .expect("test element exists")
        .1
        .children
}

/// `read` on the plan of `source` outside development.
fn planned<R>(source: &str, read: impl FnOnce(&CompileInput<'_>, RenderPlan) -> R) -> R {
    super::analyzed(source, "App.svelte", |input, resolution, _| {
        let plan = RenderPlan::build(&input, resolution, false);
        read(&input, plan)
    })
    .expect("parses")
}

#[test]
fn whitespace_context_follows_regions_and_does_not_escape_pre() {
    let source = concat!(
        "<pre>\n  {#if show}  yes  {:else}  no  {/if}",
        "{#each items as item}  {item}  {:else}  empty  {/each}</pre><p>  after  </p>"
    );
    planned(source, |input, plan| {
        let tree = input.component.compiler_syntax_tree;
        assert_eq!(
            text(&plan, element(tree, source, "p"), source, tree),
            "after"
        );
        for node in &tree.nodes {
            match &node.kind {
                NodeKind::If {
                    branches,
                    otherwise,
                } => {
                    for branch in tree.branches(*branches) {
                        assert_eq!(text(&plan, branch.body, source, tree), "  yes  ");
                        assert!(!plan.fragment(branch.body).text_first);
                    }
                    assert_eq!(
                        text(&plan, otherwise.expect("has else"), source, tree),
                        "  no  "
                    );
                }
                NodeKind::Each(each) => {
                    assert_eq!(text(&plan, each.body, source, tree), "    ");
                    assert!(plan.fragment(each.body).text_first);
                    assert_eq!(
                        text(&plan, each.fallback.expect("has fallback"), source, tree),
                        "  empty  "
                    );
                }
                _ => {}
            }
        }
    });
}

#[test]
fn plans_keep_decoded_text_and_markup_separate_and_outlive_the_parse() {
    let (plan, children, source, tree) = {
        let source = String::from("<p>&amp; &#65;</p>");
        let plan = planned(&source, |_, plan| plan);
        let component = rsvelte_svelte_syntax::parse::parse(&source).expect("parses");
        let tree = rsvelte_svelte_semantic::compiler_syntax_tree::lower(&component, &source);
        let children = element(&tree, &source, "p");
        (plan, children, source, tree)
    };
    let [Item::Text { data, raw }] = plan.fragment(children).items.as_ref() else {
        panic!("one text item")
    };
    assert_eq!(data.get(&source, &tree), "& A");
    assert_eq!(raw.get(&source, &tree), "&amp; &#65;");
    send_sync(&plan);
}

/// Each text of `element`'s children: its data, then its raw.
fn texts(source: &str, element_name: &str) -> Vec<(Text, Text)> {
    planned(source, |input, plan| {
        let children = element(input.component.compiler_syntax_tree, source, element_name);
        (plan.fragment(children).items.iter())
            .filter_map(|item| match item {
                Item::Text { data, raw } => Some((data.clone(), raw.clone())),
                Item::Node(_) | Item::Expression(_) | Item::Comment => None,
            })
            .collect()
    })
}

#[test]
fn plans_own_a_text_only_where_cleaning_changes_it() {
    let at = |start, end| Text::Source(Span::new(start, end));
    // Trimmed at both ends: a range of the source.
    assert_eq!(texts("<p>  text  </p>", "p"), [(at(5, 9), at(5, 9))]);
    // Collapsed to one space on each side, which the source has: still a range.
    assert_eq!(
        texts("<p><i></i> b <i></i></p>", "p"),
        [(at(10, 13), at(10, 13))]
    );
    // The newlines become spaces, which no range of the source holds.
    let owned = Text::Owned(" b ".into());
    assert_eq!(
        texts("<p><i></i>\nb\n<i></i></p>", "p"),
        [(owned.clone(), owned)]
    );
    // A decoded reference is the compiler tree's string; its markup is still the source's.
    let [
        (
            Text::Decoded {
                start: 0, end: 1, ..
            },
            raw,
        ),
    ] = &*texts("<p>&amp;</p>", "p")
    else {
        panic!("one decoded text")
    };
    assert_eq!(*raw, at(3, 8));
}

#[test]
fn whitespace_options_produce_separate_plans_without_changing_the_compiler_syntax_tree() {
    let source = "<p>  text  </p>";
    super::analyzed(source, "App.svelte", |mut input, resolution, _| {
        let tree = input.component.compiler_syntax_tree;
        let before = format!("{tree:?}");
        let children = element(tree, source, "p");
        let normal = RenderPlan::build(&input, resolution, false);
        input.preserve_whitespace = true;
        let preserved = RenderPlan::build(&input, resolution, false);
        assert_eq!(text(&normal, children, source, tree), "text");
        assert_eq!(text(&preserved, children, source, tree), "  text  ");
        assert_eq!(format!("{tree:?}"), before);
    })
    .expect("parses");
}

#[test]
fn empty_regions_are_valid_in_every_parent_context() {
    for source in [
        "",
        "<!-- comment -->",
        "<div/><pre/><p/>",
        "{#if show}{:else}{/if}",
    ] {
        planned(source, |input, plan| {
            let tree = input.component.compiler_syntax_tree;
            for (_, element) in tree.elements() {
                assert!(plan.fragment(element.children).items.is_empty());
                assert!(!plan.fragment(element.children).text_first);
            }
            assert!(!plan.fragment(tree.root).text_first);
        });
    }
}

#[test]
fn both_targets_reuse_the_document_plan() {
    let mut registry = Registry::new();
    rsvelte_svelte_compile::register(&mut registry);
    let document = Document::new(
        "App.svelte",
        include_str!("../preserve_whitespace/App.svelte"),
    )
    .expect("valid document");
    let context = DocumentContext::new(&document, registry.artifacts());
    let plan = context
        .get::<rsvelte_svelte_compile::Planned>()
        .as_ref()
        .expect("plan");
    let identity = context
        .get::<rsvelte_svelte_compile::Identified>()
        .as_ref()
        .expect("output identity");
    for target in [Target::Client, Target::Server] {
        let mut output = TaskOutput::default();
        rsvelte_svelte_compile::Compile {
            target,
            mapped: false,
            development: rsvelte_svelte_compile::Development::default(),
        }
        .run(&context, &mut output);
        assert!(
            output.diagnostics.is_empty(),
            "{target:?}: {:?}",
            output.diagnostics
        );
        assert!(output.files.iter().any(|file| file.name == "js"));
        assert!(std::ptr::eq(
            identity,
            context
                .get::<rsvelte_svelte_compile::Identified>()
                .as_ref()
                .expect("cached identity")
        ));
        assert!(std::ptr::eq(
            plan,
            context
                .get::<rsvelte_svelte_compile::Planned>()
                .as_ref()
                .expect("cached plan"),
        ));
    }
}

#[test]
fn both_targets_keep_the_oracle_checked_whitespace_modules() {
    let source = include_str!("../preserve_whitespace/App.svelte");
    super::analyzed(source, "App.svelte", |mut input, resolution, analysis| {
        input.preserve_whitespace = true;
        let plan = RenderPlan::build(&input, resolution, false);
        for (target, expected) in [
            (
                Target::Client,
                include_str!("../preserve_whitespace/client.js"),
            ),
            (
                Target::Server,
                include_str!("../preserve_whitespace/server.js"),
            ),
        ] {
            let allocator = oxc_allocator::Allocator::default();
            let module =
                lower::lower_with_plan(&input, resolution, analysis, target, &plan, &allocator)
                    .expect("lowers");
            let actual = rsvelte_typescript_compile::print::print(&module.program);
            assert_eq!(actual, reprinted(expected), "{target:?}");
        }
    })
    .expect("parses");
}

const fn send_sync<T: Send + Sync>(_: &T) {}

/// `javascript` as the compiler prints it, so that an official module compares by its tree.
fn reprinted(javascript: &str) -> String {
    let allocator = oxc_allocator::Allocator::default();
    let parsed =
        oxc_parser::Parser::new(&allocator, javascript, oxc_span::SourceType::mjs()).parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    rsvelte_typescript_compile::print::print(&parsed.program)
}

#[test]
fn the_mapped_task_writes_the_module_the_compile_task_writes_and_its_map() {
    let mut registry = Registry::new();
    rsvelte_svelte_compile::register(&mut registry);
    let document = Document::new(
        "App.svelte",
        include_str!("../preserve_whitespace/App.svelte"),
    )
    .expect("valid document");
    let context = DocumentContext::new(&document, registry.artifacts());
    let file = |output: &TaskOutput, name: &str| {
        (output.files.iter().find(|f| f.name == name)).map(|f| f.text.clone())
    };
    for target in [Target::Client, Target::Server] {
        let (mut plain, mut mapped) = (TaskOutput::default(), TaskOutput::default());
        rsvelte_svelte_compile::Compile {
            target,
            mapped: false,
            development: rsvelte_svelte_compile::Development::default(),
        }
        .run(&context, &mut plain);
        rsvelte_svelte_compile::Compile {
            target,
            mapped: true,
            development: rsvelte_svelte_compile::Development::default(),
        }
        .run(&context, &mut mapped);
        assert_eq!(file(&plain, "js"), file(&mapped, "js"), "{target:?}");
        assert_eq!(file(&plain, "js.map"), None);
        let map = file(&mapped, "js.map").expect("a map");
        assert!(
            map.starts_with("{\"version\":3,\"sources\":[\"App.svelte\"]"),
            "{map}"
        );
    }
}

#[test]
fn an_inspect_tag_is_planned_in_development_alone() {
    let source = "<script>let a = $state(1);</script><p>a{$inspect(a)}b</p>";
    super::analyzed(source, "App.svelte", |input, resolution, _| {
        let children = element(input.component.compiler_syntax_tree, source, "p");
        for dev in [false, true] {
            let plan = RenderPlan::build(&input, resolution, dev);
            let region = plan.fragment(children);
            let texts = |item: &Item| matches!(item, Item::Text { .. });
            assert!(region.items.iter().all(texts), "{:?}", region.items);
            assert_eq!(region.hoisted.len(), usize::from(dev));
        }
    })
    .expect("parses");
}
