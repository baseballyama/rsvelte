//! What a project's `svelte.config.js` gives the tools that read it without running it.
//!
//! They read the default export, evaluated through object literals, literals and `const`
//! variables only, as `svelte-eslint-parser` reads it (`parseConfig`).
//!
//! Of the result, the tools read `compilerOptions.runes`, `compilerOptions.experimental` and
//! `kit.files`, which is kept only when every property of it is static.
//!
//! `parseConfig` drops `compilerOptions.experimental`; a project passes it to `ESLint` by
//! importing the file into `parserOptions.svelteConfig`, and svelte-check imports the file itself.
//! rsvelte cannot run the import, so it reads those options the same static way, and a static value
//! that `compile` does not take is the invalid option it rejects. A value with code in it is
//! unknown here, so `async` stays off, and `customRenderer` is on without a module: a component may
//! then set its own, and any other is checked as one for the DOM.
//!
//! svelte-check also takes the options a `vite.config.*` passes the `SvelteKit` or Svelte plugin,
//! which Vite resolves; [`parse_vite`] reads that argument the same static way.

use std::path::Path;
use std::sync::Arc;

use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingPattern, Expression, ObjectExpression, ObjectPropertyKind, Program, PropertyKey,
    Statement,
};
use oxc_semantic::{SymbolFlags, SymbolId};
use oxc_span::SourceType;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_semantic::renderer::Renderer;
use rsvelte_typescript_semantic::semantic::Semantic;
use rsvelte_typescript_tree::Tree;
use serde::Deserialize;

mod directory;
mod preprocess;
mod renderer;
#[cfg(test)]
mod tests;
mod vite;
mod warning_filter;

pub use directory::{DirectoryConfig, absolute, in_directory, near};
pub use renderer::register_renderer;
pub use vite::parse_vite;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Kit {
    #[serde(default)]
    pub files: KitFiles,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KitFiles {
    pub routes: Option<String>,
}

/// The parts of a `svelte.config.js` the tools read. A project can have several, so each tool
/// finds the one of a document as its upstream does.
#[derive(Clone, Debug, Default)]
pub struct SvelteConfig {
    /// `compilerOptions.runes` when it is static; `<svelte:options runes>` wins over it.
    pub runes: Option<bool>,
    pub kit: Option<Kit>,
    /// `compilerOptions.experimental.async`.
    pub experimental_async: ExperimentalAsync,
    /// `compilerOptions.experimental.customRenderer` where it is set, or why `compile` rejects it.
    pub renderer: Option<Result<Renderer, String>>,
    /// `warningFilter`, or else `onwarn`, as one function: the warning to report, or `None`. Read
    /// from the file, it is a `warningFilter` that tests the warning's code and message against
    /// literals.
    pub on_warning: Option<WarningHandler>,
    /// Whether `preprocess` transpiles a `lang="ts"` script before Svelte compiles it.
    pub transpiles_typescript: bool,
}

/// `compilerOptions.experimental.async`, which Svelte's `compile` takes only as a boolean.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExperimentalAsync {
    /// Unset, `false`, or a value with code in it.
    #[default]
    Off,
    On,
    /// A static value that is not a boolean, which fails every compile.
    Invalid,
}

impl SvelteConfig {
    /// Whether `experimental.async` is on, or the error `compile` reports at the start for an
    /// invalid experimental option.
    ///
    /// # Errors
    ///
    /// The value of an option is static but none that `compile` takes.
    pub fn is_async(&self) -> Result<bool, Diagnostic> {
        let invalid = |why: &str| {
            rsvelte_svelte_syntax::svelte_diagnostics::error(
                "options_invalid_value",
                format!("Invalid compiler option: {why}"),
                Span::new(0, 0),
            )
        };
        if self.experimental_async == ExperimentalAsync::Invalid {
            return Err(invalid(
                "experimental.async should be true or false, if specified",
            ));
        }
        if let Some(Err(why)) = &self.renderer {
            return Err(invalid(why));
        }
        Ok(self.experimental_async == ExperimentalAsync::On)
    }

    /// What svelte-check uses where a component has no configuration: its own preprocessor
    /// transpiles TypeScript.
    #[must_use]
    pub fn missing() -> Self {
        Self {
            transpiles_typescript: true,
            ..Self::default()
        }
    }
}

/// A compiler warning as `svelte.config.js`'s `onwarn` and `warningFilter` see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub code: String,
    pub message: String,
}

/// The function a host builds from `svelte.config.js`.
#[derive(Clone)]
pub struct WarningHandler(pub Arc<dyn Fn(Warning) -> Option<Warning> + Send + Sync>);

impl std::fmt::Debug for WarningHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WarningHandler")
    }
}

/// The parts of the configuration in `source` that the tools read.
///
/// # Errors
///
/// The source does not parse, which makes `svelte-eslint-parser` fail on every document.
pub fn parse(source: &str) -> Result<SvelteConfig, String> {
    parse_file(Path::new("svelte.config.js"), source)
}

/// [`parse`] for the file at `path`, which may be TypeScript.
fn parse_file(path: &Path, source: &str) -> Result<SvelteConfig, String> {
    Ok(read(source, source_type(path), Options::DefaultExport)?
        .unwrap_or_default()
        .config())
}

/// How the config file at `path` reads: a `.cjs` as a module too, which some hold.
fn source_type(path: &Path) -> SourceType {
    let typescript = path.extension().is_some_and(|it| it == "ts" || it == "mts");
    if typescript {
        SourceType::ts()
    } else {
        SourceType::mjs()
    }
}

/// Where a file holds the configuration object.
#[derive(Clone, Copy)]
enum Options {
    /// The default export, as a `svelte.config.*` gives it.
    DefaultExport,
    /// The argument of the `SvelteKit` or Svelte plugin in a `vite.config.*`.
    VitePlugin,
}

/// The options of the object `find` names in the program in `source`.
fn read(source: &str, source_type: SourceType, find: Options) -> Result<Option<Read>, String> {
    let end = u32::try_from(source.len()).map_err(|e| format!("the file is too large: {e}"))?;
    let (tree, program) = Tree::build(source, |builder| {
        (builder.program(Span::new(0, end), source_type)).map_err(Into::into)
    })
    .map_err(|error| format!("does not parse: {}", error.message))?;
    let semantic = Semantic::program(tree, program);
    let evaluator = Evaluator {
        semantic: &semantic,
    };
    let program = semantic.tree().get_program(program);
    let config = match find {
        Options::DefaultExport => evaluator.default_export(program),
        Options::VitePlugin => evaluator.vite_plugin_options(program),
    };
    Ok(config.map(|config| evaluator.config(program, config)))
}

/// The options one file sets; `None` for one it leaves unset or sets with code.
#[derive(Default)]
struct Read {
    runes: Option<bool>,
    kit: Option<Kit>,
    experimental_async: Option<ExperimentalAsync>,
    renderer: Option<Result<Renderer, String>>,
    on_warning: Option<WarningHandler>,
    transpiles_typescript: Option<bool>,
}

impl Read {
    /// These options, each where it is set, else `base`'s.
    fn over(self, base: Self) -> Self {
        Self {
            runes: self.runes.or(base.runes),
            kit: self.kit.or(base.kit),
            experimental_async: self.experimental_async.or(base.experimental_async),
            renderer: self.renderer.or(base.renderer),
            on_warning: self.on_warning.or(base.on_warning),
            transpiles_typescript: self.transpiles_typescript.or(base.transpiles_typescript),
        }
    }

    fn config(self) -> SvelteConfig {
        SvelteConfig {
            runes: self.runes,
            kit: self.kit,
            experimental_async: self.experimental_async.unwrap_or_default(),
            renderer: self.renderer,
            on_warning: self.on_warning,
            transpiles_typescript: self.transpiles_typescript.unwrap_or_default(),
        }
    }
}

/// A value `parseConfig` knows: a static value, or an object literal whose properties it
/// evaluates when asked.
#[derive(Clone, Debug)]
enum Evaluated<'a> {
    Static(Static),
    Object(&'a ObjectExpression<'a>),
}

/// A value without code in it. Regular expressions and big integers are static but never what a
/// rule reads, so they are `Other`.
#[derive(Clone, Debug, PartialEq)]
enum Static {
    Undefined,
    Null,
    Boolean(bool),
    Number(f64),
    String(String),
    Other,
    Object(Vec<(String, Self)>),
}

/// One step from a declared name to the variable's identifier (`parsePatternAssign`).
enum Step<'a> {
    Member(String),
    /// A default value, taken when the value so far is `undefined`.
    Default(&'a Expression<'a>),
}

/// `Boolean(value)` of a static value other than `undefined` and `null`, which mean unset. A
/// regular expression is truthy; a big integer is too unless it is `0n`, which `Other` loses.
fn truthy(value: Static) -> Option<bool> {
    Some(match value {
        Static::Undefined | Static::Null => return None,
        Static::Boolean(value) => value,
        Static::Number(value) => value != 0.0 && !value.is_nan(),
        Static::String(value) => !value.is_empty(),
        Static::Other | Static::Object(_) => true,
    })
}

/// How deep evaluation may nest; a deeper configuration names itself (`const a = b, b = a`).
const MAX_DEPTH: usize = 64;

struct Evaluator<'a> {
    semantic: &'a Semantic,
}

impl<'a> Evaluator<'a> {
    /// The expression the program exports as its default.
    fn exported(program: &'a Program<'a>) -> Option<&'a Expression<'a>> {
        program.body.iter().find_map(|s| match s {
            Statement::ExportDefaultDeclaration(export) => export.declaration.as_expression(),
            _ => None,
        })
    }

    /// The object literal a `svelte.config.*` exports.
    fn default_export(&self, program: &'a Program<'a>) -> Option<&'a ObjectExpression<'a>> {
        match self.expression(Self::exported(program)?, 0)? {
            Evaluated::Object(config) => Some(config),
            Evaluated::Static(_) => None,
        }
    }

    /// The options of a configuration object, in a `svelte.config.*` or a plugin's argument.
    fn config(&self, program: &'a Program<'a>, config: &'a ObjectExpression<'a>) -> Read {
        let options = match self.property(config, "compilerOptions", 0) {
            Some(Evaluated::Object(options)) => Some(options),
            _ => None,
        };
        let runes = options.and_then(|options| self.flag(options, "runes"));
        let experimental =
            match options.and_then(|options| self.property(options, "experimental", 0)) {
                Some(Evaluated::Object(experimental)) => Some(experimental),
                _ => None,
            };
        // Svelte's option validation takes only a boolean; anything else fails every compile.
        let experimental_async = experimental.and_then(|experimental| {
            let value = self.property(experimental, "async", 0)?;
            match self.to_static(&value, 0)? {
                Static::Undefined => None,
                Static::Boolean(false) => Some(ExperimentalAsync::Off),
                Static::Boolean(true) => Some(ExperimentalAsync::On),
                _ => Some(ExperimentalAsync::Invalid),
            }
        });
        let kit = match self.property(config, "kit", 0) {
            Some(Evaluated::Object(kit)) => Some(Kit {
                files: KitFiles {
                    routes: self.routes(kit),
                },
            }),
            _ => None,
        };
        let on_warning = options
            .and_then(|options| self.function(options, "warningFilter"))
            .and_then(|function| self.warning_filter(function))
            .map(|filter| {
                WarningHandler(Arc::new(move |warning: Warning| {
                    filter.holds(&warning).then_some(warning)
                }))
            });
        Read {
            runes,
            kit,
            experimental_async,
            renderer: experimental.and_then(|experimental| self.renderer(experimental)),
            on_warning,
            transpiles_typescript: (self.function(config, "preprocess"))
                .map(|preprocess| self.transpiles_typescript(program, preprocess)),
        }
    }

    /// The value of property `key` of an object literal where it is code, such as a function:
    /// the last one wins, and a key or spread it cannot evaluate makes it unknown.
    fn function(&self, object: &'a ObjectExpression<'a>, key: &str) -> Option<&'a Expression<'a>> {
        for property in object.properties.iter().rev() {
            let ObjectPropertyKind::ObjectProperty(property) = property else {
                return None;
            };
            if self.key(&property.key, 0)? == key {
                return Some(&property.value);
            }
        }
        None
    }

    /// A static property's truth, or `None` when it is unset or has code in it.
    fn flag(&self, object: &'a ObjectExpression<'a>, key: &str) -> Option<bool> {
        self.property(object, key, 0)
            .and_then(|value| self.to_static(&value, 0))
            .and_then(truthy)
    }

    fn routes(&self, kit: &'a ObjectExpression<'a>) -> Option<String> {
        let files = self
            .property(kit, "files", 0)
            .and_then(|files| self.to_static(&files, 0));
        match files {
            Some(Static::Object(properties)) => properties
                .into_iter()
                .rev()
                .find(|(key, _)| key == "routes")
                .and_then(|(_, value)| match value {
                    Static::String(routes) => Some(routes),
                    _ => None,
                }),
            _ => None,
        }
    }

    fn expression(&self, node: &'a Expression<'a>, depth: usize) -> Option<Evaluated<'a>> {
        if depth > MAX_DEPTH {
            return None;
        }
        Some(match node {
            Expression::StringLiteral(string) => {
                Evaluated::Static(Static::String(string.value.display().to_string()))
            }
            Expression::NumericLiteral(number) => Evaluated::Static(Static::Number(number.value)),
            Expression::BooleanLiteral(boolean) => {
                Evaluated::Static(Static::Boolean(boolean.value))
            }
            Expression::NullLiteral(_) => Evaluated::Static(Static::Null),
            Expression::RegExpLiteral(_) | Expression::BigIntLiteral(_) => {
                Evaluated::Static(Static::Other)
            }
            Expression::ObjectExpression(object) => Evaluated::Object(object),
            Expression::Identifier(identifier) => {
                let scoping = self.semantic.scoping();
                let symbol = identifier
                    .reference_id
                    .get()
                    .and_then(|reference| scoping.get_reference(reference).symbol_id());
                return symbol.map_or_else(
                    || {
                        (identifier.name == "undefined")
                            .then_some(Evaluated::Static(Static::Undefined))
                    },
                    |symbol| self.identifier(symbol, depth + 1),
                );
            }
            _ => return None,
        })
    }

    /// A `const` variable's value, through the pattern that declares it (`parseIdentifier`).
    fn identifier(&self, symbol: SymbolId, depth: usize) -> Option<Evaluated<'a>> {
        let scoping = self.semantic.scoping();
        if !scoping
            .symbol_flags(symbol)
            .contains(SymbolFlags::ConstVariable)
        {
            return None;
        }
        let AstKind::VariableDeclarator(declarator) = self
            .semantic
            .nodes()
            .kind(scoping.symbol_declaration(symbol))
        else {
            return None;
        };
        let initializer = declarator.init.as_ref()?;
        let mut value = self.expression(initializer, depth)?;
        let mut steps = Vec::new();
        Self::steps(symbol, &declarator.id, &mut steps)?;
        for step in steps {
            match step {
                Step::Member(name) => {
                    let Evaluated::Object(object) = value else {
                        return None;
                    };
                    value = self.property(object, &name, depth)?;
                }
                Step::Default(default) => {
                    if matches!(value, Evaluated::Static(Static::Undefined)) {
                        value = self.expression(default, depth)?;
                    }
                }
            }
        }
        Some(value)
    }

    /// The steps from `pattern` to `target`. As upstream, an object or array pattern looks only
    /// at its first named property or element.
    fn steps(
        target: SymbolId,
        pattern: &'a BindingPattern<'a>,
        out: &mut Vec<Step<'a>>,
    ) -> Option<()> {
        match pattern {
            BindingPattern::BindingIdentifier(identifier) => {
                (identifier.symbol_id.get() == Some(target)).then_some(())
            }
            BindingPattern::AssignmentPattern(assignment) => {
                out.push(Step::Default(&assignment.right));
                Self::steps(target, &assignment.left, out)
            }
            BindingPattern::ObjectPattern(object) => {
                let (name, value) = object.properties.iter().find_map(|property| {
                    let name = match &property.key {
                        PropertyKey::StaticIdentifier(key) => key.name.as_str().to_owned(),
                        PropertyKey::StaticStringLiteral(key) | PropertyKey::StringLiteral(key) => {
                            key.value.display().to_string()
                        }
                        PropertyKey::StaticNumericLiteral(key)
                        | PropertyKey::NumericLiteral(key) => {
                            rsvelte_typescript_semantic::number::number(key.value)
                        }
                        _ => return None,
                    };
                    Some((name, &property.value))
                })?;
                out.push(Step::Member(name));
                Self::steps(target, value, out)
            }
            BindingPattern::ArrayPattern(array) => {
                let (index, element) = array
                    .elements
                    .iter()
                    .enumerate()
                    .find_map(|(i, e)| e.as_binding_pattern().map(|e| (i, e)))?;
                out.push(Step::Member(index.to_string()));
                Self::steps(target, element, out)
            }
        }
    }

    /// The value of property `key` of an object literal (`getProperty`): the last one wins, and a
    /// key or spread it cannot evaluate makes a missing key unknown rather than `undefined`.
    fn property(
        &self,
        object: &'a ObjectExpression<'a>,
        key: &str,
        depth: usize,
    ) -> Option<Evaluated<'a>> {
        let mut unknown = false;
        for property in object.properties.iter().rev() {
            match property {
                ObjectPropertyKind::ObjectProperty(property) => {
                    match self.key(&property.key, depth) {
                        Some(name) if name == key => {
                            return self.expression(&property.value, depth + 1);
                        }
                        Some(_) => {}
                        None => unknown = true,
                    }
                }
                // A method is a function, which has no value to evaluate.
                ObjectPropertyKind::MethodProperty(method) => match self.key(&method.key, depth) {
                    Some(name) if name == key => return None,
                    Some(_) => {}
                    None => unknown = true,
                },
                ObjectPropertyKind::SpreadProperty(spread) => {
                    if let Some(Evaluated::Object(spread)) =
                        self.expression(&spread.argument, depth + 1)
                        && let Some(value) = self.property(spread, key, depth + 1)
                    {
                        return Some(value);
                    }
                    unknown = true;
                }
            }
        }
        (!unknown).then_some(Evaluated::Static(Static::Undefined))
    }

    /// A property's name (`getKey`).
    fn key(&self, key: &'a PropertyKey<'a>, depth: usize) -> Option<String> {
        match key {
            PropertyKey::StaticIdentifier(name) => return Some(name.name.as_str().to_owned()),
            PropertyKey::StaticStringLiteral(name) => {
                return Some(name.value.display().to_string());
            }
            PropertyKey::StaticNumericLiteral(number) => {
                return Some(rsvelte_typescript_semantic::number::number(number.value));
            }
            _ => {}
        }
        match self.to_static(
            &self.expression(key.as_expression()?, depth + 1)?,
            depth + 1,
        )? {
            Static::String(name) => Some(name),
            Static::Number(number) => Some(rsvelte_typescript_semantic::number::number(number)),
            Static::Boolean(value) => Some(value.to_string()),
            Static::Null => Some("null".to_owned()),
            Static::Undefined => Some("undefined".to_owned()),
            Static::Other | Static::Object(_) => None,
        }
    }

    /// The value without code in it (`getStatic`), or `None` when any part of it has code.
    fn to_static(&self, value: &Evaluated<'a>, depth: usize) -> Option<Static> {
        if depth > MAX_DEPTH {
            return None;
        }
        let object = match value {
            Evaluated::Static(value) => return Some(value.clone()),
            Evaluated::Object(object) => *object,
        };
        let mut out: Vec<(String, Static)> = Vec::new();
        for property in &object.properties {
            match property {
                ObjectPropertyKind::ObjectProperty(property) => {
                    let name = self.key(&property.key, depth)?;
                    let value =
                        self.to_static(&self.expression(&property.value, depth + 1)?, depth + 1)?;
                    out.push((name, value));
                }
                ObjectPropertyKind::MethodProperty(_) => return None,
                ObjectPropertyKind::SpreadProperty(spread) => {
                    let spread = self.expression(&spread.argument, depth + 1)?;
                    if let Static::Object(properties) = self.to_static(&spread, depth + 1)? {
                        out.extend(properties);
                    }
                }
            }
        }
        Some(Static::Object(out))
    }
}
