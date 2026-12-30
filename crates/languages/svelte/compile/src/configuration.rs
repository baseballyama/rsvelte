use rsvelte_plugin_interface::{Contract, Function};

use crate::Renderer;

#[derive(Clone, Copy, Debug)]
pub struct CssHashInput<'a> {
    pub name: &'a str,
    pub filename: &'a str,
    pub css: &'a str,
}

#[derive(Debug)]
pub struct CssHash;

impl Contract for CssHash {
    type Input<'a> = CssHashInput<'a>;
    type Output = String;

    const IDENTIFIER: &'static str = "svelte.compile.css-hash";
    const VERSION: u32 = 1;
}

/// The `css` option as a function: it gets the component's filename and returns `"injected"` or
/// `"external"`.
#[derive(Debug)]
pub struct StylesheetDecision;

impl Contract for StylesheetDecision {
    type Input<'a> = &'a str;
    type Output = String;

    const IDENTIFIER: &'static str = "svelte.compile.css";
    const VERSION: u32 = 1;
}

/// Where a component's stylesheet goes: the `css` option.
#[derive(Clone, Debug, Default)]
pub enum StylesheetPlacement {
    /// Only into the result's `css`.
    #[default]
    External,
    /// Into the module too, which adds it, as `<svelte:options css="injected" />` asks.
    Injected,
    /// Where a function says for each component.
    Decided(Function<StylesheetDecision>),
}

#[derive(Clone, Debug, Default)]
pub struct Configuration {
    pub css_hash: Option<Function<CssHash>>,
    /// The `customElement` option: every component is a custom element too.
    pub custom_element: bool,
    pub preserve_whitespace: bool,
    pub stylesheet: StylesheetPlacement,
    /// The `experimental.async` option.
    pub experimental_async: bool,
    /// The `experimental.customRenderer` option.
    pub renderer: Renderer,
}
