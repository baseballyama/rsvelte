//! What a project's `svelte.config.js` gives the tools that read it without running it.
//!
//! They read the default export, evaluated through object literals, literals and `const`
//! variables only, as `svelte-eslint-parser` reads it (`parseConfig`).
//!
//! Of the result, the tools read `compilerOptions.runes`, `compilerOptions.experimental.async` and
//! `kit.files`, which is kept only when every property of it is static.
//!
//! `parseConfig` drops `compilerOptions.experimental.async`; a project passes it to `ESLint` by
//! importing the file into `parserOptions.svelteConfig`, and svelte-check imports the file itself.
//! rsvelte cannot run the import, so it reads that option the same static way, and a static value
//! that is not a boolean is the invalid option `compile` rejects. A value with code in it is
//! unknown here, so the option stays off.
//!
//! svelte-check also takes the options a `vite.config.*` passes the `SvelteKit` or Svelte plugin,
//! which Vite resolves; [`parse_vite`] reads that argument the same static way.

use std::sync::Arc;

use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrayExpressionElement, BindingPattern, Expression, ImportDeclarationSpecifier,
    ObjectExpression, ObjectPropertyKind, Program, PropertyKey, Statement,
};
use oxc_semantic::{SymbolFlags, SymbolId};
use oxc_span::SourceType;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_semantic::semantic::Semantic;
use rsvelte_typescript_tree::Tree;
use serde::Deserialize;

#[cfg(test)]
mod tests;
mod warning_filter;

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
    /// `warningFilter`, or else `onwarn`, as one function: the warning to report, or `None`. Read
    /// from the file, it is a `warningFilter` that tests the warning's code and message against
    /// literals.
    pub on_warning: Option<WarningHandler>,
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

impl ExperimentalAsync {
    /// The option as `compile` takes it, or the error it reports at the start for an invalid one.
    ///
    /// # Errors
    ///
    /// The value is static but no boolean.
    pub fn enabled(self) -> Result<bool, Diagnostic> {
        match self {
            Self::Off => Ok(false),
            Self::On => Ok(true),
            Self::Invalid => Err(rsvelte_svelte_syntax::svelte_diagnostics::error(
                "options_invalid_value",
                "Invalid compiler option: experimental.async should be true or false, if \
                 specified",
                Span::new(0, 0),
            )),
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
    Ok(read(source, SourceType::mjs(), Options::DefaultExport)?
        .unwrap_or_default()
        .config())
}

/// The plugins whose options svelte-check takes from a `vite.config.*`, in the order it looks for
/// them: the module that exports each, and the export.
const VITE_PLUGINS: [(&str, &str); 2] = [
    ("@sveltejs/kit/vite", "sveltekit"),
    ("@sveltejs/vite-plugin-svelte", "svelte"),
];

/// The options a `vite.config.*` passes the `SvelteKit` or Svelte plugin as an object literal.
///
/// `path` names the file and `source` is its text. The options win over those of
/// `svelte_config`, the `svelte.config.*` beside it, which the plugin reads too. `None` when no
/// plugin call has such an argument, or the file does not parse, where svelte-check falls back to
/// the `svelte.config.*`.
#[must_use]
pub fn parse_vite(
    path: &std::path::Path,
    source: &str,
    svelte_config: Option<&str>,
) -> Option<SvelteConfig> {
    let source_type = SourceType::from_path(path).unwrap_or_else(|_| SourceType::mjs());
    let inline = read(source, source_type, Options::VitePlugin).ok()??;
    let base = svelte_config
        .and_then(|source| read(source, SourceType::mjs(), Options::DefaultExport).ok())
        .flatten()
        .unwrap_or_default();
    Some(inline.over(base).config())
}

/// Where a file holds the configuration object.
#[derive(Clone, Copy)]
enum Options {
    /// The default export, as a `svelte.config.*` gives it.
    DefaultExport,
    /// The argument of a plugin of [`VITE_PLUGINS`] in a `vite.config.*`.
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
    Ok(config.map(|config| evaluator.config(config)))
}

/// The options one file sets; `None` for one it leaves unset or sets with code.
#[derive(Default)]
struct Read {
    runes: Option<bool>,
    kit: Option<Kit>,
    experimental_async: Option<ExperimentalAsync>,
    on_warning: Option<WarningHandler>,
}

impl Read {
    /// These options, each where it is set, else `base`'s.
    fn over(self, base: Self) -> Self {
        Self {
            runes: self.runes.or(base.runes),
            kit: self.kit.or(base.kit),
            experimental_async: self.experimental_async.or(base.experimental_async),
            on_warning: self.on_warning.or(base.on_warning),
        }
    }

    fn config(self) -> SvelteConfig {
        SvelteConfig {
            runes: self.runes,
            kit: self.kit,
            experimental_async: self.experimental_async.unwrap_or_default(),
            on_warning: self.on_warning,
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

    /// The object literal a `vite.config.*` passes the first plugin of [`VITE_PLUGINS`] it calls
    /// in `plugins`, in its default export or the object `defineConfig` takes.
    fn vite_plugin_options(&self, program: &'a Program<'a>) -> Option<&'a ObjectExpression<'a>> {
        let mut exported = Self::exported(program)?;
        if let Expression::CallExpression(call) = exported.without_parentheses()
            && let Expression::Identifier(callee) = &call.callee
            && callee.name == "defineConfig"
        {
            exported = call.arguments.first()?.as_expression()?;
        }
        let Evaluated::Object(config) = self.expression(exported, 0)? else {
            return None;
        };
        let plugins = self.function(config, "plugins")?;
        let mut calls = Vec::new();
        Self::calls(plugins, &mut calls, 0);
        VITE_PLUGINS.iter().find_map(|&(module, export)| {
            calls.iter().find_map(|call| {
                let Expression::Identifier(callee) = &call.callee else {
                    return None;
                };
                if !self.imports(program, callee, module, export) {
                    return None;
                }
                match self.expression(call.arguments.first()?.as_expression()?, 0)? {
                    Evaluated::Object(options) => Some(options),
                    Evaluated::Static(_) => None,
                }
            })
        })
    }

    /// The calls in a `plugins` array, which Vite flattens, nested arrays and spreads included.
    fn calls(
        node: &'a Expression<'a>,
        out: &mut Vec<&'a oxc_ast::ast::CallExpression<'a>>,
        depth: usize,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        match node.without_parentheses() {
            Expression::CallExpression(call) => out.push(call),
            Expression::ArrayExpression(array) => {
                for element in &array.elements {
                    match element {
                        ArrayExpressionElement::SpreadElement(spread) => {
                            Self::calls(&spread.argument, out, depth + 1);
                        }
                        element => {
                            if let Some(element) = element.as_expression() {
                                Self::calls(element, out, depth + 1);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether `name` is the binding of `import { export } from 'module'` in `program`.
    fn imports(
        &self,
        program: &'a Program<'a>,
        name: &oxc_ast::ast::IdentifierReference<'a>,
        module: &str,
        export: &str,
    ) -> bool {
        let scoping = self.semantic.scoping();
        let Some(symbol) = name
            .reference_id
            .get()
            .and_then(|reference| scoping.get_reference(reference).symbol_id())
        else {
            return false;
        };
        program.body.iter().any(|statement| {
            let Statement::ImportDeclaration(import) = statement else {
                return false;
            };
            import.source.value == module
                && import.specifiers.iter().flatten().any(|specifier| {
                    matches!(specifier, ImportDeclarationSpecifier::ImportSpecifier(specifier)
                        if specifier.imported.name() == export
                            && specifier.local.symbol_id.get() == Some(symbol))
                })
        })
    }

    /// The options of a configuration object, in a `svelte.config.*` or a plugin's argument.
    fn config(&self, config: &'a ObjectExpression<'a>) -> Read {
        let options = match self.property(config, "compilerOptions", 0) {
            Some(Evaluated::Object(options)) => Some(options),
            _ => None,
        };
        let runes = options.and_then(|options| self.flag(options, "runes"));
        // Svelte's option validation takes only a boolean; anything else fails every compile.
        let experimental_async =
            match options.map(|options| self.property(options, "experimental", 0)) {
                Some(Some(Evaluated::Object(experimental))) => match self
                    .property(experimental, "async", 0)
                    .and_then(|value| self.to_static(&value, 0))
                {
                    None | Some(Static::Undefined) => None,
                    Some(Static::Boolean(false)) => Some(ExperimentalAsync::Off),
                    Some(Static::Boolean(true)) => Some(ExperimentalAsync::On),
                    Some(_) => Some(ExperimentalAsync::Invalid),
                },
                _ => None,
            };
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
            on_warning,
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
