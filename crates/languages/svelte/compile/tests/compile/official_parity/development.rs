//! `dev: true` and `hmr: true` builds, pinned to svelte 5.62.0's output with `filename:
//! 'src/App.svelte'`, whitespace removed and quotes made double.

use rsvelte_svelte_compile::{
    CompileOptions, Development, ModuleCompileOptions, Target, compile, compile_module,
};

fn squash(code: &str) -> String {
    code.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '\'' { '"' } else { c })
        .collect()
}

fn component(source: &str, generate: Target, development: Development) -> String {
    let options = CompileOptions {
        filename: "src/App.svelte".to_owned(),
        generate,
        development,
        ..CompileOptions::default()
    };
    let compiled = compile(source, &options).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    squash(&compiled.js.code)
}

#[test]
fn a_member_write_whose_value_is_used_goes_through_assign_unless_an_element_handles_it() {
    let source = "<script>let o = $state({}); function f() { return (o.a ??= []); }</script>\
        <button onclick={() => (o.b = [])}>x</button><svelte:window onclick={() => (o.c = [])} />";
    let expected = "import\"svelte/internal/init-operations\";import\"svelte/internal/disclose-vers\
     ion\";App[$.FILENAME]=\"src/App.svelte\";import*as$from\"svelte/internal/client\";varroot=$.ad\
     d_locations($.from_html(`<button>x</button>`),App[$.FILENAME],[[1,74]]);exportdefaultfunctionA\
     pp($$anchor,$$props){$.check_target(new.target);$.push($$props,true,App);leto=$.tag_proxy($.pr\
     oxy({}),\"o\");functionf(){return$.assign(o,\"a\",\"??=\",()=>[],\"src/\u{200b}App.svelte:1:51\
     \");}var$$exports={...$.legacy_api()};varbutton=root();$.event(\"click\",$.window,functionclic\
     k(){return$.assign(o,\"c\",\"=\",[],\"src/\u{200b}App.svelte:1:150\");});$.delegated(\"click\"\
     ,button,functionclick_1(){returno.b=[];});root.hydrate_assign_locations(button);$.append($$anc\
     hor,button);return$.pop($$exports);}$.delegate([\"click\"]);";
    assert_eq!(
        component(source, Target::Client, Development::DEV),
        expected
    );
}

#[test]
fn a_prop_mutated_or_bound_through_a_member_is_validated_as_owned() {
    let source = "<script>let { p } = $props(); function f() { p.x.y = 1; }</script>\
        <input bind:value={p.v} />";
    let expected = "import\"svelte/internal/init-operations\";import\"svelte/internal/disclose-vers\
     ion\";App[$.FILENAME]=\"src/App.svelte\";import*as$from\"svelte/internal/client\";varroot=$.ad\
     d_locations($.from_html(`<input/>`),App[$.FILENAME],[[1,66]]);exportdefaultfunctionApp($$ancho\
     r,$$props){$.check_target(new.target);$.push($$props,true,App);var$$ownership_validator=$.crea\
     te_ownership_validator($$props);letp=$.prop($$props,\"p\",7);functionf(){$$ownership_validator\
     .mutation([\"p\",\"x\",\"y\"],p().x.y=1,1,45);}var$$exports={...$.legacy_api()};varinput\
     =root();$.remove_input_defaults(input);$.validate_binding(\"bind:value={p.v}\",[],p,()=>\"v\",\
     1,73);$.bind_value(input,functionget(){returnp().v;},functionset($$value){$$ownership_validato\
     r.mutation([\"p\",\"v\"],p().v=$$value,1,85);});root.hydrate_assign_locations(input);$.a\
     ppend($$anchor,input);return$.pop($$exports);}";
    assert_eq!(
        component(source, Target::Client, Development::DEV),
        expected
    );
}

#[test]
fn the_server_renders_in_a_named_context_and_records_each_element() {
    let expected = "App[$.FILENAME]=\"src/App.svelte\";import*as$from\"svelte/internal/server\";fun\
     ctionApp($$renderer,$$props){$$renderer.component(($$renderer)=>{$$renderer.push(`<p>`);$.push\
     _element($$renderer,\"p\",1,0);$$renderer.push(`1</p>`);$.pop_element();},App);}App.render=fun\
     ction(){thrownewError(\"Component.render(...)isnolongervalidinSvelte5.Seehttps://svelte.dev/do\
     cs/svelte/v5-migration-guide#Components-are-no-longer-classesformoreinformation\");};exportdef\
     aultApp;";
    assert_eq!(
        component("<p>{1}</p>", Target::Server, Development::DEV),
        expected
    );
}

#[test]
fn the_server_checks_a_snippet_a_render_tag_cannot_resolve() {
    let source = "<script>let { children, a } = $props();</script>\
        {@render children?.()}{@render a()}";
    let expected = "App[$.FILENAME]=\"src/App.svelte\";import*as$from\"svelte/internal/server\";fu\
     nctionApp($$renderer,$$props){$$renderer.component(($$renderer)=>{let{children,a}=$$props;$.v\
     alidate_snippet(children,true)?.($$renderer);$$renderer.push(`<!---->`);$.validate_snippet(a)\
     ($$renderer);$$renderer.push(`<!---->`);},App);}App.render=function(){thrownewError(\"Compone\
     nt.render(...)isnolongervalidinSvelte5.Seehttps://svelte.dev/docs/svelte/v5-migration-guide#C\
     omponents-are-no-longer-classesformoreinformation\");};exportdefaultApp;";
    assert_eq!(
        component(source, Target::Server, Development::DEV),
        expected
    );
}

#[test]
fn hot_replacement_wraps_the_component_before_it_is_exported() {
    let source = "<script>let a = $state(1);</script><p>{a}</p>";
    let compiled = component(source, Target::Client, Development::HMR);
    let expected = "if(import.meta.hot){App=$.hmr(App);import.meta.hot.accept((module)=>{if(!module\
     )return;App[$.HMR].update(module.default);});}exportdefaultApp;";
    assert!(compiled.ends_with(expected), "{compiled}");
}

#[test]
fn a_module_traces_a_function_that_starts_with_inspect_trace() {
    let options = ModuleCompileOptions {
        filename: "src/a.svelte.js".to_owned(),
        generate: Target::Client,
        dev: true,
        ..ModuleCompileOptions::default()
    };
    let source = "export function f() { $inspect.trace(); return 1; }";
    let compiled = compile_module(source, &options).expect("compiles");
    let expected = "import*as$from\"svelte/internal/client\";import\"svelte/internal/flags/tracing\
     \";exportfunctionf(){return$.trace(()=>\"f(src/\u{200b}a.svelte.js:1:7)\",()=>{return1;});}";
    assert!(
        squash(&compiled.js.code).ends_with(expected),
        "{}",
        compiled.js.code
    );
}

#[test]
fn svelte_ignore_turns_off_the_checks_it_names() {
    let source = "<script>let { item, h } = $props();</script><!-- svelte-ignore ownership_invalid_\
     mutation --><input bind:value={item.x} /><!-- svelte-ignore hydration_html_changed --><div>{@h\
     tml h}</div>";
    let expected = "import\"svelte/internal/init-operations\";import\"svelte/internal/disclose-vers\
     ion\";App[$.FILENAME]=\"src/App.svelte\";import*as$from\"svelte/internal/client\";varroot=$.ad\
     d_locations($.from_html(`<input/><div></div>`,1),App[$.FILENAME],[[1,93],[1,167]]);exportdefau\
     ltfunctionApp($$anchor,$$props){$.check_target(new.target);$.push($$props,true,App);letitem=$.\
     prop($$props,\"item\",7);var$$exports={...$.legacy_api()};varfragment=root();varinput=$.first_\
     child(fragment);$.remove_input_defaults(input);$.validate_binding(\"bind:value={item.x}\",[],i\
     tem,()=>\"x\",1,100);vardiv=$.sibling(input);$.html(div,()=>$$props.h,true,void0,void0,true,[A\
     pp[$.FILENAME],1,172]);$.reset(div);$.bind_value(input,functionget(){returnitem().x;},function\
     set($$value){item().x=$$value;});root.hydrate_assign_locations(fragment);$.append($$anchor,fra\
     gment);return$.pop($$exports);}";
    assert_eq!(
        component(source, Target::Client, Development::DEV),
        expected
    );
}

#[test]
fn a_component_arrow_writes_unchecked_only_as_a_child_of_a_fragment() {
    let source = "<script>import C from './C.svelte'; let o = $state({}); let v = {};</script><C f=\
     {() => (o.x = v)} /><div><C f={() => (o.y = v)} /></div>";
    let expected = "import\"svelte/internal/init-operations\";import\"svelte/internal/disclose-vers\
     ion\";App[$.FILENAME]=\"src/App.svelte\";import*as$from\"svelte/internal/client\";importCfrom\
     \"./C.svelte\";varroot=$.add_locations($.from_html(`<!><div><!></div>`,1),App[$.FILENAME],[[1,\
     101]]);exportdefaultfunctionApp($$anchor,$$props){$.check_target(new.target);$.push($$props,tr\
     ue,App);leto=$.tag_proxy($.proxy({}),\"o\");letv={};var$$exports={...$.legacy_api()};varfragme\
     nt=root();varnode=$.first_child(fragment);$.add_svelte_meta(()=>C(node,{f:()=>o.x=v}),\"compon\
     ent\",App,1,76,{componentTag:\"C\"});vardiv=$.sibling(node);varnode_1=$.child(div);$.add_svelt\
     e_meta(()=>C(node_1,{f:()=>$.assign(o,\"y\",\"=\",v,\"src/\u{200b}App.svelte:1:119\")}),\"comp\
     onent\",App,1,106,{componentTag:\"C\"});$.reset(div);root.hydrate_assign_locations(fragment);$\
     .append($$anchor,fragment);return$.pop($$exports);}";
    assert_eq!(
        component(source, Target::Client, Development::DEV),
        expected
    );
}

#[test]
fn an_injected_stylesheet_carries_its_source_map() {
    let source = r#"<svelte:options css="injected" /><p>x</p><style>p { color: red; }</style>"#;
    let expected = "import\"svelte/internal/init-operations\";import\"svelte/internal/disclose-vers\
     ion\";App[$.FILENAME]=\"src/App.svelte\";import*as$from\"svelte/internal/client\";varroot=$.ad\
     d_locations($.from_html(`<pclass=\"svelte-1n46o8q\">x</p>`),App[$.FILENAME],[[1,33]]);const$$c\
     ss={hash:\"svelte-1n46o8q\",code:\"p.svelte-1n46o8q{color:red;}\\n/*#sourceMappingURL=data:app\
     lication/json;charset=utf-8;base64,eyJ2ZXJzaW9uIjozLCJmaWxlIjoiQXBwLnN2ZWx0ZSIsInNvdXJjZXMiOls\
     iQXBwLnN2ZWx0ZSJdLCJzb3VyY2VzQ29udGVudCI6WyI8c3ZlbHRlOm9wdGlvbnMgY3NzPVwiaW5qZWN0ZWRcIiAvPjxwP\
     ng8L3A+PHN0eWxlPnAgeyBjb2xvcjogcmVkOyB9PC9zdHlsZT4iXSwibmFtZXMiOltdLCJtYXBwaW5ncyI6IkFBQWdELGd\
     CQUFDLENBQUMsRUFBRSxVQUFVIn0=*/\"};exportdefaultfunctionApp($$anchor,$$props){$.check_target(n\
     ew.target);$.push($$props,true,App);$.append_styles($$anchor,$$css);var$$exports={...$.legacy_\
     api()};varp=root();root.hydrate_assign_locations(p);$.append($$anchor,p);return$.pop($$exports\
     );}";
    assert_eq!(
        component(source, Target::Client, Development::DEV),
        expected
    );
}

#[test]
fn hot_replacement_keeps_the_server_anchor_of_a_lone_component() {
    // From svelte 5.63.0: only a component is replaced, so a lone render tag still needs no anchor.
    let imported = "<script>import B from './B.svelte'; let { p } = $props();</script>";
    let lone = "B($$renderer,{});";
    for (markup, call, anchored) in [
        ("<B />", lone, true),
        ("{#if p}<B />{/if}", lone, true),
        (
            "{#snippet s()}x{/snippet}{@render s()}",
            "s($$renderer);",
            false,
        ),
    ] {
        let source = format!("{imported}{markup}");
        let hot = component(&source, Target::Server, Development::HMR);
        let anchor = format!("{call}$$renderer.push(`<!---->`);");
        assert!(hot.contains(call), "{markup}: {hot}");
        assert_eq!(hot.contains(&anchor), anchored, "{markup}: {hot}");
        let cold = component(&source, Target::Server, Development::DEV);
        assert!(!cold.contains(&anchor), "{markup}: {cold}");
    }
}
