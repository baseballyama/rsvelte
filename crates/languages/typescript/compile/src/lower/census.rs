//! What the lowering reads from the whole file before it rewrites any of it.

use oxc_ast::ast::{
    BindingIdentifier, Class, ClassType, Declaration, ExportDeclaration,
    ExportDefaultDeclarationKind, Function, FunctionType, IdentifierName, IdentifierReference,
    LabelIdentifier, Program, Statement, TSEnumDeclaration, TSGlobalDeclaration,
    TSImportEqualsDeclaration, TSNamespaceDeclaration, TSNamespaceDeclarationBody,
};
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::Scoping;
use oxc_span::Span;
use oxc_syntax::scope::{ScopeFlags, ScopeId};
use oxc_syntax::symbol::{SymbolFlags, SymbolId};
use rustc_hash::{FxHashMap, FxHashSet};

use super::evaluate::Evaluated;
use crate::instantiation::Instantiation;

/// Whether `program` declares an enum, a namespace or a `global` block outside an ambient
/// context.
pub(super) fn has_runtime_declaration(program: &Program<'_>) -> bool {
    let mut finder = Finder { found: false };
    finder.visit_program(program);
    finder.found
}

struct Finder {
    found: bool,
}

impl<'a> Visit<'a> for Finder {
    fn visit_statement(&mut self, it: &Statement<'a>) {
        if !self.found {
            walk::walk_statement(self, it);
        }
    }

    fn visit_ts_enum_declaration(&mut self, it: &TSEnumDeclaration<'a>) {
        self.found |= !it.declare;
    }

    fn visit_ts_namespace_declaration(&mut self, it: &TSNamespaceDeclaration<'a>) {
        self.found |= !it.declare;
    }

    fn visit_ts_global_declaration(&mut self, it: &TSGlobalDeclaration<'a>) {
        self.found |= !it.declare;
    }
}

/// Whether `scope` is `ancestor` or inside it.
pub(super) fn within(scoping: &Scoping, mut scope: ScopeId, ancestor: ScopeId) -> bool {
    loop {
        if scope == ancestor {
            return true;
        }
        match scoping.scope_parent_id(scope) {
            Some(parent) => scope = parent,
            None => return false,
        }
    }
}

pub(super) struct Census<'a> {
    /// The namespaces TypeScript emits, as the erasure decides them too.
    instantiation: Instantiation,
    /// The value of each enum member, by its symbol.
    values: FxHashMap<SymbolId, Evaluated>,
    /// The variables and aliases a namespace exports, which TypeScript reads through its object.
    exported_variables: FxHashSet<SymbolId>,
    /// The object each enum and namespace body declares, by its scope.
    objects: FxHashMap<ScopeId, Object>,
    /// Per object declared more than once, the value names all its declarations give it.
    merged: FxHashMap<Object, FxHashSet<&'a str>>,
    /// The parameter of each namespace body that declares the namespace's own name inside.
    renamed: FxHashMap<ScopeId, String>,
    /// The name of each class without one that a namespace exports as its default, by its span.
    default_names: FxHashMap<Span, String>,
    /// The names in the file, gathered only where a namespace exports a pattern, whose reads need
    /// new names.
    identifiers: FxHashSet<&'a str>,
    /// How many new names [`Census::temporary`] has tried.
    temporaries: u32,
}

impl<'a> Census<'a> {
    pub(super) fn new(
        scoping: &Scoping,
        program: &Program<'a>,
        values: FxHashMap<SymbolId, Evaluated>,
    ) -> Self {
        let census = Census {
            instantiation: Instantiation::new(program),
            values,
            exported_variables: FxHashSet::default(),
            objects: FxHashMap::default(),
            merged: FxHashMap::default(),
            renamed: FxHashMap::default(),
            default_names: FxHashMap::default(),
            identifiers: FxHashSet::default(),
            temporaries: 0,
        };
        let mut reader = Reader {
            census,
            expression_names: FxHashSet::default(),
            roots: FxHashMap::default(),
            members: FxHashMap::default(),
            declarations: FxHashMap::default(),
            namespaces: Vec::new(),
            enclosing: Vec::new(),
            exported: false,
            anonymous_defaults: Vec::new(),
            exports_pattern: false,
        };
        reader.visit_program(program);
        let Reader {
            mut census,
            declarations,
            namespaces,
            expression_names,
            anonymous_defaults,
            exports_pattern,
            ..
        } = reader;
        if exports_pattern {
            census.identifiers = Identifiers::of(program);
        }
        census
            .merged
            .retain(|object, _| declarations.get(object).is_some_and(|&n| n > 1));
        census.rename(
            scoping,
            program,
            (&namespaces, &expression_names),
            &anonymous_defaults,
        );
        census
    }

    /// Whether TypeScript emits `namespace`.
    pub(super) fn emits(&self, namespace: &TSNamespaceDeclaration<'_>) -> bool {
        !namespace.declare && self.instantiation.emits(namespace)
    }

    pub(super) fn value(&self, member: SymbolId) -> Option<&Evaluated> {
        self.values.get(&member)
    }

    pub(super) fn exports_variable(&self, symbol: SymbolId) -> bool {
        self.exported_variables.contains(&symbol)
    }

    /// The value names the other declarations of the enum or namespace whose body is `scope`
    /// give it, which TypeScript resolves before the scopes around it.
    pub(super) fn merged(&self, scope: ScopeId) -> Option<&FxHashSet<&'a str>> {
        self.merged.get(self.objects.get(&scope)?)
    }

    /// The name TypeScript gives `class`, a class without one that a namespace exports as its
    /// default.
    pub(super) fn default_name(&self, class: &Class<'_>) -> Option<&str> {
        self.default_names.get(&class.span).map(String::as_str)
    }

    /// The parameter TypeScript names a namespace's body with, if not the namespace's name.
    /// A name the file does not use, in TypeScript's order of `_a` to `_z`, then `_1` on.
    pub(super) fn temporary(&mut self) -> String {
        loop {
            let n = self.temporaries;
            self.temporaries += 1;
            let name = (u8::try_from(n).ok().filter(|n| *n < 26)).map_or_else(
                || format!("_{}", n - 25),
                |letter| format!("_{}", char::from(b'a' + letter)),
            );
            let mut generated = self.renamed.values().chain(self.default_names.values());
            if !self.identifiers.contains(name.as_str()) && !generated.any(|g| *g == name) {
                return name;
            }
        }
    }

    /// Starts the new names over at `at`, as each function TypeScript emits names its own from
    /// `_a`; returns where they were.
    pub(super) const fn restart_temporaries(&mut self, at: u32) -> u32 {
        std::mem::replace(&mut self.temporaries, at)
    }

    pub(super) fn renamed(&self, scope: ScopeId) -> Option<&str> {
        self.renamed.get(&scope).map(String::as_str)
    }

    /// TypeScript's `generateNameForModuleOrEnum`: a namespace whose body declares a local value of
    /// its own name gets `N_1`, the first such name no identifier in the file has. An enum
    /// declares no locals, so it keeps its name; nor are an enum's members or the name of a
    /// function or class expression locals. A class a namespace exports as its default without a
    /// name gets `default_1`, from the same names.
    fn rename(
        &mut self,
        scoping: &Scoping,
        program: &Program<'a>,
        (namespaces, expression_names): (&[Namespace<'a>], &FxHashSet<SymbolId>),
        anonymous_defaults: &[Span],
    ) {
        let names: FxHashSet<&str> = namespaces.iter().map(|n| n.name).collect();
        if names.is_empty() && anonymous_defaults.is_empty() {
            return;
        }
        let mut same_name: FxHashMap<&str, Vec<SymbolId>> = FxHashMap::default();
        for symbol in scoping.symbol_ids() {
            let name = scoping.symbol_name(symbol);
            let flags = scoping.symbol_flags(symbol);
            let local = flags.intersects(SymbolFlags::Value | SymbolFlags::Import)
                && !flags.contains(SymbolFlags::EnumMember)
                && !expression_names.contains(&symbol);
            if names.contains(name) && local {
                same_name.entry(name).or_default().push(symbol);
            }
        }
        let mut identifiers: Option<FxHashSet<&str>> = None;
        let mut generated = FxHashSet::default();
        for namespace in namespaces {
            let shadowed = same_name.get(namespace.name).is_some_and(|symbols| {
                (symbols.iter())
                    .any(|&s| within(scoping, scoping.symbol_scope_id(s), namespace.scope))
            });
            if !shadowed {
                continue;
            }
            let identifiers = identifiers.get_or_insert_with(|| Identifiers::of(program));
            // `makeUniqueName` adds no `_` after one.
            let separator = if namespace.name.ends_with('_') {
                ""
            } else {
                "_"
            };
            let mut suffix = 1;
            let name = loop {
                let name = format!("{}{separator}{suffix}", namespace.name);
                if !identifiers.contains(name.as_str()) && !generated.contains(&name) {
                    break name;
                }
                suffix += 1;
            };
            generated.insert(name.clone());
            self.renamed.insert(namespace.scope, name);
        }
        for &span in anonymous_defaults {
            let identifiers = identifiers.get_or_insert_with(|| Identifiers::of(program));
            let mut suffix = 1;
            let name = loop {
                let name = format!("default_{suffix}");
                if !identifiers.contains(name.as_str()) && !generated.contains(&name) {
                    break name;
                }
                suffix += 1;
            };
            generated.insert(name.clone());
            self.default_names.insert(span, name);
        }
    }
}

struct Namespace<'a> {
    name: &'a str,
    scope: ScopeId,
}

/// An enum or a namespace as TypeScript merges its declarations: those of one symbol, and those a
/// namespace exports under one name from any of its declarations.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Object(u32);

struct Reader<'a> {
    census: Census<'a>,
    /// The names of function and class expressions, which their own scopes declare.
    expression_names: FxHashSet<SymbolId>,
    roots: FxHashMap<SymbolId, Object>,
    members: FxHashMap<(Object, &'a str), Object>,
    /// How many declarations each object has.
    declarations: FxHashMap<Object, u32>,
    /// The emitted namespaces, in the order TypeScript names their parameters.
    namespaces: Vec<Namespace<'a>>,
    /// The objects of the namespaces around what is visited.
    enclosing: Vec<Object>,
    /// Whether the enum or namespace visited next is exported from the one around it.
    exported: bool,
    /// The classes without a name the emitted namespaces export as their default, in order.
    anonymous_defaults: Vec<Span>,
    /// Whether an emitted namespace exports a pattern, which TypeScript reads through new names.
    exports_pattern: bool,
}

impl<'a> Reader<'a> {
    /// Records a declaration of `name`, whose body is `scope`, with the value names it gives.
    fn declared(
        &mut self,
        name: &'a str,
        symbol: Option<SymbolId>,
        scope: ScopeId,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Option<Object> {
        let next = Object(u32::try_from(self.roots.len() + self.members.len()).ok()?);
        let object = match (std::mem::take(&mut self.exported), self.enclosing.last()) {
            (true, Some(&parent)) => *self.members.entry((parent, name)).or_insert(next),
            _ => *self.roots.entry(symbol?).or_insert(next),
        };
        self.census.objects.insert(scope, object);
        *self.declarations.entry(object).or_default() += 1;
        self.census.merged.entry(object).or_default().extend(names);
        Some(object)
    }

    /// TypeScript reads an exported alias as a member even when it names a type or a module.
    fn alias(&mut self, import: &TSImportEqualsDeclaration<'a>, names: &mut Vec<&'a str>) {
        self.census
            .exported_variables
            .extend(import.id.symbol_id.get());
        names.push(import.id.name.as_str());
    }
}

impl<'a> Visit<'a> for Reader<'a> {
    fn visit_ts_namespace_declaration(&mut self, it: &TSNamespaceDeclaration<'a>) {
        if !self.census.emits(it) {
            self.exported = false;
            return;
        }
        self.namespaces.push(Namespace {
            name: it.id.name.as_str(),
            scope: it.scope_id(),
        });
        let mut names = Vec::new();
        if let TSNamespaceDeclarationBody::TSModuleBlock(block) = &it.body {
            for statement in &block.body {
                // TypeScript numbers a body's own default classes before the namespaces in it.
                if let Statement::ExportDefaultDeclaration(export) = statement
                    && let ExportDefaultDeclarationKind::ClassDeclaration(class) =
                        &export.declaration
                    && class.id.is_none()
                {
                    self.anonymous_defaults.push(class.span);
                }
                let Statement::ExportDeclaration(export) = statement else {
                    continue;
                };
                match &export.declaration {
                    Declaration::VariableDeclaration(variables) => {
                        for declarator in &variables.declarations {
                            self.exports_pattern |= !declarator.id.is_binding_identifier();
                            for id in declarator.id.get_binding_identifiers() {
                                self.census.exported_variables.extend(id.symbol_id.get());
                                names.push(id.name.as_str());
                            }
                        }
                    }
                    Declaration::TSImportEqualsDeclaration(import) => {
                        self.alias(import, &mut names);
                    }
                    // TypeScript looks a merged name up as a value.
                    Declaration::TSInterfaceDeclaration(_)
                    | Declaration::TSTypeAliasDeclaration(_)
                    | Declaration::TSExternalModuleDeclaration(_)
                    | Declaration::TSGlobalDeclaration(_) => {}
                    Declaration::TSNamespaceDeclaration(n) if !self.census.emits(n) => {}
                    declaration => names.extend(declaration.id().map(|id| id.name.as_str())),
                }
            }
        }
        let name = it.id.name.as_str();
        let object = self.declared(name, it.id.symbol_id.get(), it.scope_id(), names);
        self.enclosing.extend(object);
        match &it.body {
            TSNamespaceDeclarationBody::TSModuleBlock(block) => self.visit_ts_module_block(block),
            // The inner names of `namespace A.B` are exported.
            TSNamespaceDeclarationBody::TSNamespaceDeclaration(inner) => {
                self.exported = true;
                self.visit_ts_namespace_declaration(inner);
            }
        }
        if object.is_some() {
            self.enclosing.pop();
        }
    }

    fn visit_export_declaration(&mut self, it: &ExportDeclaration<'a>) {
        self.exported = matches!(
            it.declaration,
            Declaration::TSEnumDeclaration(_) | Declaration::TSNamespaceDeclaration(_)
        );
        walk::walk_export_declaration(self, it);
        self.exported = false;
    }

    fn visit_ts_enum_declaration(&mut self, it: &TSEnumDeclaration<'a>) {
        if it.declare {
            self.exported = false;
            return;
        }
        let names = (it.body.members.iter()).filter_map(|m| m.id.static_name().as_str());
        let names: Vec<&'a str> = names.collect();
        let name = it.id.name.as_str();
        self.declared(name, it.id.symbol_id.get(), it.body.scope_id(), names);
        walk::walk_ts_enum_declaration(self, it);
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        if it.r#type == FunctionType::FunctionExpression {
            (self.expression_names).extend(it.id.as_ref().and_then(|id| id.symbol_id.get()));
        }
        walk::walk_function(self, it, flags);
    }

    fn visit_class(&mut self, it: &Class<'a>) {
        if it.r#type == ClassType::ClassExpression {
            (self.expression_names).extend(it.id.as_ref().and_then(|id| id.symbol_id.get()));
        }
        walk::walk_class(self, it);
    }
}

/// Every name the file spells, TypeScript's `sourceFile.identifiers`.
#[derive(Default)]
struct Identifiers<'a> {
    names: FxHashSet<&'a str>,
}

impl<'a> Identifiers<'a> {
    fn of(program: &Program<'a>) -> FxHashSet<&'a str> {
        let mut collector = Self::default();
        collector.visit_program(program);
        collector.names
    }
}

impl<'a> Visit<'a> for Identifiers<'a> {
    fn visit_identifier_name(&mut self, it: &IdentifierName<'a>) {
        self.names.insert(it.name.as_str());
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        self.names.insert(it.name.as_str());
    }

    fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'a>) {
        self.names.insert(it.name.as_str());
    }

    fn visit_label_identifier(&mut self, it: &LabelIdentifier<'a>) {
        self.names.insert(it.name.as_str());
    }
}
