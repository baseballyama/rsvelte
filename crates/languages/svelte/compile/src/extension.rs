use rsvelte_kernel::computation::registry::Registry;
use rsvelte_plugin_interface::{
    CallError, Contract, Extension, Function, FunctionReference, Settings, TextContract,
};
use serde::Deserialize;

use crate::{Configuration, CssHash, Renderer, StylesheetDecision, StylesheetPlacement};

pub static EXTENSION: Extension = Extension {
    identifier: "svelte.compile",
    install,
};

static STYLESHEET_HASH: TextContract = TextContract {
    identifier: CssHash::IDENTIFIER,
    version: CssHash::VERSION,
    arguments: &["name", "filename", "css"],
};

static STYLESHEET: TextContract = TextContract {
    identifier: StylesheetDecision::IDENTIFIER,
    version: StylesheetDecision::VERSION,
    arguments: &["filename"],
};

/// `css`: a value, or a function that returns one for each component.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum StylesheetOption {
    Value(String),
    Function(FunctionReference),
}

/// `experimental.customRenderer`: on with `true`, or the module every component renders with.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RendererValue {
    Enabled(bool),
    Module(String),
}

impl RendererValue {
    fn renderer(&self) -> Result<Renderer, CallError> {
        match self {
            Self::Enabled(true) => Ok(Renderer::Enabled(None)),
            Self::Enabled(false) => Err(CallError(
                "`experimental.customRenderer` is true or a module".to_owned(),
            )),
            Self::Module(module) => Renderer::named(module.clone()).map_err(CallError),
        }
    }
}

/// `experimental`, all of whose options are read.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Experimental {
    #[serde(default, rename = "async")]
    asynchronous: bool,
    #[serde(default, rename = "customRenderer")]
    renderer: Option<RendererValue>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    #[serde(default, rename = "cssHash")]
    stylesheet_hash: Option<FunctionReference>,
    #[serde(default, rename = "customElement")]
    custom_element: bool,
    #[serde(default, rename = "preserveWhitespace")]
    preserve_whitespace: bool,
    #[serde(default, rename = "css")]
    stylesheet: Option<StylesheetOption>,
    #[serde(default)]
    experimental: Experimental,
}

fn install(registry: &mut Registry, settings: &mut Settings) -> Result<(), CallError> {
    let Some(options) = settings.options::<Options>(EXTENSION.identifier)? else {
        crate::register(registry);
        return Ok(());
    };
    let stylesheet_hash = options
        .value
        .stylesheet_hash
        .as_ref()
        .map(|reference| {
            let function = settings.functions().resolve(reference, &STYLESHEET_HASH)?;
            Ok::<_, CallError>(Function::<CssHash>::new(move |input| {
                function.call(&[input.name, input.filename, input.css])
            }))
        })
        .transpose()?;
    let stylesheet = match &options.value.stylesheet {
        None => StylesheetPlacement::External,
        Some(StylesheetOption::Value(value)) => {
            if crate::injects_stylesheet(Some(value)).map_err(CallError)? {
                StylesheetPlacement::Injected
            } else {
                StylesheetPlacement::External
            }
        }
        Some(StylesheetOption::Function(reference)) => {
            let function = settings.functions().resolve(reference, &STYLESHEET)?;
            StylesheetPlacement::Decided(Function::<StylesheetDecision>::new(move |filename| {
                function.call(&[filename])
            }))
        }
    };
    let renderer = (options.value.experimental.renderer.as_ref())
        .map_or(Ok(Renderer::Dom), RendererValue::renderer)?;
    crate::register_with_configuration(
        registry,
        Configuration {
            css_hash: stylesheet_hash,
            custom_element: options.value.custom_element,
            preserve_whitespace: options.value.preserve_whitespace,
            stylesheet,
            experimental_async: options.value.experimental.asynchronous,
            renderer,
        },
    );
    Ok(())
}
