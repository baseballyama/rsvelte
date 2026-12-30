//! What the compiler warns about, and the analysis errors it raises, without generating code.
//!
//! A subset of Svelte 5's: [`CompileWarnings::CODES`] names what is checked, so a consumer can
//! tell "not warned" from "not checked". [`CompileWarnings::warnings`] holds every warning;
//! [`CompileWarnings::compiled`] leaves out the ones a `svelte-ignore` comment ignores.

use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::svelte_diagnostics::{error, warning};
use rsvelte_svelte_syntax::syntax_tree::{Component, Script};
use rsvelte_typescript_tree::{ProgramIdentifier, Tree, document_span};

use crate::analyze::Analysis;
use crate::compiler_syntax_tree::CompilerSyntaxTree;
use crate::resolve::Resolution;

mod a11y;
mod awaits;
mod component;
mod exports;
mod found;
mod ignore;
mod raised;
mod rest_props;
mod runes;
mod script;
mod selectors;
mod setup;
mod stylesheet_analysis;
mod template;
#[cfg(test)]
mod tests;
mod transitions;
mod updates;

use component::{component_errors, deprecated_tag};
use exports::{state_exports, unused_exports};
use found::{Found, VisitOrder};
pub use ignore::code_for_v5;
pub use raised::{Phase, Raised, Section};
pub use rest_props::rest_prop_member_errors;
pub use runes::dollar_name_errors;
use runes::{custom_element, declaration_errors, names_custom_element, runes};
use selectors::unused_selectors;
use template::Template;
pub use transitions::TransitionDirections;

#[derive(Debug, Default)]
pub struct CompileWarnings {
    /// In the order the compiler emits them, `svelte-ignore` not applied.
    pub warnings: Vec<Diagnostic>,
    /// Per warning, whether a `svelte-ignore` the compiler reads covers it.
    pub ignored: Vec<bool>,
    /// Analysis errors, with when the compiler raises each; it stops at the first.
    pub errors: Vec<(Raised, Diagnostic)>,
    /// The `await`s that are `experimental_async` errors unless that option is on.
    pub awaits: Vec<Span>,
    /// Whether the compiler is in runes mode, given or inferred.
    pub runes: bool,
    /// Whether [`Options::server`] changes the warnings.
    pub by_target: bool,
    /// How many of `warnings`, from the first, the compiler emits before its analysis: it names
    /// their file as the caller gave it, before it drops `rootDir`.
    pub before_analysis: usize,
}

impl CompileWarnings {
    /// The warning codes this module checks.
    pub const CODES: &[&str] = &[
        "a11y_accesskey",
        "a11y_aria_activedescendant_has_tabindex",
        "a11y_aria_attributes",
        "a11y_autocomplete_valid",
        "a11y_autofocus",
        "a11y_autoplay",
        "a11y_click_events_have_key_events",
        "a11y_consider_explicit_label",
        "a11y_distracting_elements",
        "a11y_figcaption_index",
        "a11y_figcaption_parent",
        "a11y_hidden",
        "a11y_img_redundant_alt",
        "a11y_incorrect_aria_attribute_type",
        "a11y_incorrect_aria_attribute_type_boolean",
        "a11y_incorrect_aria_attribute_type_idlist",
        "a11y_incorrect_aria_attribute_type_integer",
        "a11y_incorrect_aria_attribute_type_token",
        "a11y_incorrect_aria_attribute_type_tokenlist",
        "a11y_incorrect_aria_attribute_type_tristate",
        "a11y_interactive_supports_focus",
        "a11y_invalid_attribute",
        "a11y_label_has_associated_control",
        "a11y_media_has_caption",
        "a11y_misplaced_role",
        "a11y_misplaced_scope",
        "a11y_missing_attribute",
        "a11y_missing_content",
        "a11y_mouse_events_have_key_events",
        "a11y_no_abstract_role",
        "a11y_no_interactive_element_to_noninteractive_role",
        "a11y_no_noninteractive_element_interactions",
        "a11y_no_noninteractive_element_to_interactive_role",
        "a11y_no_noninteractive_tabindex",
        "a11y_no_redundant_roles",
        "a11y_no_static_element_interactions",
        "a11y_positive_tabindex",
        "a11y_role_has_required_aria_props",
        "a11y_role_supports_aria_props",
        "a11y_role_supports_aria_props_implicit",
        "a11y_unknown_aria_attribute",
        "a11y_unknown_role",
        "action_deprecated",
        "attribute_avoid_is",
        "attribute_global_event_reference",
        "attribute_illegal_colon",
        "attribute_invalid_property_name",
        "attribute_quoted",
        "await_block_deprecated",
        "bidirectional_control_characters",
        "bind_invalid_each_rest",
        "block_empty",
        "class_directive_deprecated",
        "component_name_lowercase",
        "const_tag_deprecated",
        "css_unused_selector",
        "custom_element_props_identifier",
        "debug_tag_deprecated",
        "element_implicitly_closed",
        "element_invalid_self_closing_tag",
        "event_directive_deprecated",
        "export_let_unused",
        "legacy_code",
        "legacy_component_creation",
        "let_directive_deprecated",
        "node_invalid_placement_ssr",
        "non_reactive_update",
        "options_deprecated_accessors",
        "options_deprecated_immutable",
        "options_missing_custom_element",
        "perf_avoid_inline_class",
        "perf_avoid_nested_class",
        "reactive_declaration_invalid_placement",
        "script_context_deprecated",
        "script_unknown_attribute",
        "slot_attribute_deprecated",
        "slot_element_deprecated",
        "slots_deprecated",
        "state_referenced_locally",
        "store_rune_conflict",
        "svelte_component_deprecated",
        "svelte_element_invalid_this",
        "svelte_fragment_deprecated",
        "svelte_self_deprecated",
        "unknown_code",
    ];
    /// Every code Svelte warns with, the runtime warnings `svelte-ignore` also names included: a
    /// `svelte-ignore` of another code ignores nothing.
    pub const SVELTE_CODES: &[&str] = &include!("warnings/vendor/codes.rs");

    /// The warnings `compile` returns: those no `svelte-ignore` of the compiler's covers.
    pub fn compiled(&self) -> impl Iterator<Item = &Diagnostic> {
        self.warnings
            .iter()
            .zip(&self.ignored)
            .filter(|(_, ignored)| !**ignored)
            .map(|(warning, _)| warning)
    }

    /// How many of [`Self::compiled`], from the first, come before the analysis.
    #[must_use]
    pub fn compiled_before_analysis(&self) -> usize {
        (self.ignored.iter().take(self.before_analysis))
            .filter(|ignored| !**ignored)
            .count()
    }
}

/// `SlotElement`'s check of a `<slot>`'s `name`, given its static text (`None` for any other
/// value): the error's code and message.
#[must_use]
pub fn slot_name_error(name: Option<&str>) -> Option<(&'static str, &'static str)> {
    match name {
        None => Some((
            "slot_element_invalid_name",
            "slot attribute must be a static value",
        )),
        Some("default") => Some((
            "slot_element_invalid_name_default",
            "`default` is a reserved word — it cannot be used as a slot name",
        )),
        Some(_) => None,
    }
}

/// The compile options that change what the compiler warns about.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// The `runes` option: `None` infers runes mode from the component. `<svelte:options runes>`
    /// overrides it.
    pub runes: Option<bool>,
    /// The `customElement` option.
    pub custom_element: bool,
    /// `generate: 'server'`, whose markup turns on a boolean attribute given an empty string.
    pub server: bool,
    /// The `experimental.async` option, which deprecates `{#await}`.
    pub experimental_async: bool,
}

impl Options {
    /// What eslint-plugin-svelte compiles with: the `runes` of `compilerOptions`, and
    /// `customElement` when `<svelte:options>` names `tag` or `customElement`.
    #[must_use]
    pub fn linting(component: &Component, source: &str, runes: Option<bool>) -> Self {
        let names = |name| component.svelte_option(source, name).is_some();
        Self {
            runes,
            custom_element: names("tag") || names("customElement"),
            ..Self::default()
        }
    }
}

/// The warnings of `component` from the file `filename`, `None` when the caller names no file;
/// `analysis` is needed only for its style sheet.
#[must_use]
pub fn warnings(
    component: &Component,
    compiler_syntax_tree: &CompilerSyntaxTree,
    resolution: &Resolution,
    analysis: Option<&Analysis>,
    source: &str,
    filename: Option<&str>,
    options: Options,
) -> CompileWarnings {
    let mut out = CompileWarnings {
        awaits: awaits::suspending_awaits(component, compiler_syntax_tree, resolution),
        ..CompileWarnings::default()
    };
    deprecated_tag(component, source, &mut out.errors);
    let runes = runes(component, resolution, source, &out.awaits, options.runes);
    out.runes = runes;
    let javascript = &component.javascript;
    let instance = component.instance.as_ref().map(|s| s.program);
    let module = component.module.as_ref().map(|s| s.program);
    out.errors.extend(dollar_name_errors(
        javascript, instance, module, resolution, runes,
    ));
    out.errors.extend(rest_prop_member_errors(
        javascript, instance, module, resolution, runes,
    ));
    declaration_errors(component, resolution, runes, &mut out.errors);
    let mut found = Found::default();
    let is_custom_element = names_custom_element(component, source) || options.custom_element;
    let none = rustc_hash::FxHashMap::default();
    let exported = if runes {
        resolution.exported_by_specifier()
    } else {
        &none
    };
    setup::warnings(component, source, options, &mut found);
    script::walk(
        &Scripts::of(component),
        Some(compiler_syntax_tree),
        resolution,
        runes,
        options,
        exported,
        &mut found,
    );
    custom_element(component, resolution, source, is_custom_element, &mut found);
    // Upstream names an unknown file `Self.svelte`.
    let (name, basename) = filename.map_or_else(
        || ("Self".to_owned(), "Self.svelte"),
        |filename| {
            let basename = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
            (crate::identifiers::component_name(filename), basename)
        },
    );
    let mut template = Template::new(
        template::Context {
            component,
            source,
            resolution,
            runes,
            custom_element: is_custom_element,
            options,
            custom_renderer: compiler_syntax_tree.custom_renderer,
            name: &name,
            basename,
        },
        &mut found,
        &mut out.errors,
    );
    template.fragment(component.root, a11y::Parent::None);
    let bind_this = std::mem::take(&mut template.bind_this);
    component_errors(
        component,
        resolution,
        source,
        template
            .event_directive
            .filter(|_| template.event_attributes),
        template.first_slot.map(|(_, at)| at),
        is_custom_element,
        &mut out.errors,
    );
    if runes {
        updates::non_reactive_updates(component, resolution, &bind_this, exported, &mut found);
    } else {
        unused_exports(component, resolution, source, &mut found);
        state_exports(component, resolution, &mut out.errors);
    }
    late_deprecations(component, resolution, source, is_custom_element, &mut found);
    if let Some(Ok(sheet)) = component.style.as_ref().map(|s| &s.sheet)
        && let Some(found) = stylesheet_analysis::first_error(&sheet.rules, source)
    {
        let raised = Raised {
            phase: Phase::Stylesheet,
            section: Section::Template,
            at: found.span.start_offset,
        };
        out.errors.push((raised, found));
    }
    if let Some(analysis) = analysis {
        stylesheet_warnings(component, analysis, source, runes, &mut found);
    }
    let regions = ignore::regions(component, compiler_syntax_tree, source, runes, &mut found);
    out.by_target = found.by_target;
    let (found, silenced) = found.finish(&VisitOrder::of(component, source));
    out.ignored = ignore::ignored(&found, &regions);
    for (ignored, silenced) in out.ignored.iter_mut().zip(silenced) {
        *ignored |= silenced;
    }
    (out.before_analysis, out.warnings) = found::emitted(found);
    out
}

/// The deprecations upstream warns about once the walks end: `context="module"`, then each read
/// of `$$slots` outside a custom element.
fn late_deprecations(
    component: &Component,
    resolution: &Resolution,
    source: &str,
    custom_element: bool,
    found: &mut Found,
) {
    setup::script_context(component, source, found);
    if custom_element {
        return;
    }
    for (_, references) in resolution.unbound(|name| name == "$$slots") {
        for reference in references {
            found.push(
                found::Stage::Bindings,
                0,
                warning(
                    "slots_deprecated",
                    "`$$slots` is deprecated. Check whether the corresponding snippet prop was \
                        provided instead",
                    document_span(resolution.reference_span(reference)),
                ),
            );
        }
    }
}

/// `css_unused_selector`, kept and marked ignored when the comment before `<style>` ignores it.
fn stylesheet_warnings(
    component: &Component,
    analysis: &Analysis,
    source: &str,
    runes: bool,
    found: &mut Found,
) {
    if let Some(style) = &component.style
        && let Ok(sheet) = &style.sheet
    {
        if selectors::ignored(component, source, runes, found) {
            found.silence(style.span, "css_unused_selector");
        }
        unused_selectors(&sheet.rules, analysis, source, found);
    }
}

/// Upstream `analyze_module`'s warnings for a `.svelte.js` or `.svelte.ts` module: its script
/// visitors, in runes mode, over `program` of `javascript`, and the `svelte-ignore` comments in it.
#[must_use]
pub fn module_warnings(
    javascript: &Tree,
    program: ProgramIdentifier,
    resolution: &Resolution,
    source: &str,
    options: Options,
) -> CompileWarnings {
    let scripts = Scripts {
        javascript,
        module: Some(ScriptPart {
            program,
            content: Span::new(0, source.len() as u32),
        }),
        instance: None,
        file: true,
    };
    let mut found = Found::default();
    script::walk(
        &scripts,
        None,
        resolution,
        true,
        options,
        &rustc_hash::FxHashMap::default(),
        &mut found,
    );
    let regions = ignore::module_regions(&scripts, source, &mut found);
    let (found, _) = found.finish(&VisitOrder::default());
    CompileWarnings {
        ignored: ignore::ignored(&found, &regions),
        warnings: found.into_iter().map(|(_, warning)| warning).collect(),
        runes: true,
        ..CompileWarnings::default()
    }
}

/// The scripts the walks visit: a component's module and instance, or a module file's program.
pub(super) struct Scripts<'a> {
    pub(super) javascript: &'a Tree,
    pub(super) module: Option<ScriptPart>,
    pub(super) instance: Option<ScriptPart>,
    /// A module file, which upstream analyzes without a component's `ast_type`.
    pub(super) file: bool,
}

#[derive(Clone, Copy)]
pub(super) struct ScriptPart {
    pub(super) program: ProgramIdentifier,
    /// The text the program covers.
    pub(super) content: Span,
}

impl<'a> Scripts<'a> {
    pub(super) fn of(component: &'a Component) -> Self {
        let part = |script: &Option<Script>| {
            script.as_ref().map(|s| ScriptPart {
                program: s.program,
                content: s.content,
            })
        };
        Self {
            javascript: &component.javascript,
            module: part(&component.module),
            instance: part(&component.instance),
            file: false,
        }
    }

    /// The module, then the instance, as the compiler walks them.
    pub(super) fn sections(&self) -> impl Iterator<Item = (Section, ScriptPart)> {
        [
            (Section::Module, self.module),
            (Section::Instance, self.instance),
        ]
        .into_iter()
        .filter_map(|(section, script)| Some((section, script?)))
    }
}

/// The nodes `svelte-ignore` comments cover, which also turn off the runtime checks a development
/// build adds for the codes they name.
#[derive(Debug, Default)]
pub struct Ignores(Vec<ignore::Region>);

impl Ignores {
    /// The regions of a component compiled in runes mode or not.
    #[must_use]
    pub fn of_component(
        component: &Component,
        compiler_syntax_tree: &CompilerSyntaxTree,
        source: &str,
        runes: bool,
    ) -> Self {
        if !source.contains("svelte-ignore") {
            return Self::default();
        }
        let mut found = Found::default();
        Self(ignore::regions(
            component,
            compiler_syntax_tree,
            source,
            runes,
            &mut found,
        ))
    }

    /// The regions of a `.svelte.js` or `.svelte.ts` module.
    #[must_use]
    pub fn of_module(javascript: &Tree, program: ProgramIdentifier, source: &str) -> Self {
        if !source.contains("svelte-ignore") {
            return Self::default();
        }
        let scripts = Scripts {
            javascript,
            module: Some(ScriptPart {
                program,
                content: Span::new(0, source.len() as u32),
            }),
            instance: None,
            file: true,
        };
        let mut found = Found::default();
        Self(ignore::module_regions(&scripts, source, &mut found))
    }

    /// Whether a comment naming `code` covers the node at `span`.
    #[must_use]
    pub fn covers(&self, span: Span, code: &str) -> bool {
        self.0.iter().any(|r| {
            r.span.start_offset <= span.start_offset
                && span.end_offset <= r.span.end_offset
                && r.codes.iter().any(|c| c == code)
        })
    }
}
