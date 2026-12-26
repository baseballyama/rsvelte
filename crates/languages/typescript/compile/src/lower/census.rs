//! What the lowering reads from the whole file before it rewrites any of it.

use oxc_ast::ast::{
    BindingIdentifier, Declaration, ExportDeclaration, IdentifierName, IdentifierReference,
    LabelIdentifier, Program, Statement, TSEnumDeclaration, TSImportEqualsDeclaration,
    TSNamespaceDeclaration, TSNamespaceDeclarationBody,
};
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::Scoping;
use oxc_syntax::scope::ScopeId;
use oxc_syntax::symbol::{SymbolFlags, SymbolId};
use rustc_hash::{FxHashMap, FxHashSet};

/// Whether `program` declares an enum or a namespace outside an ambient context.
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
}

/// Whether TypeScript emits `namespace`, as oxc's binder decides for this declaration of its
/// symbol: TypeScript's `getModuleInstanceState`, a const enum counting as a value since
/// `transpileModule` preserves it.
pub(super) fn emits(scoping: &Scoping, namespace: &TSNamespaceDeclaration<'_>) -> bool {
    let Some(symbol) = namespace.id.symbol_id.get() else {
        return false;
    };
    let flags = (scoping.symbol_redeclarations(symbol).iter())
        .find(|declaration| declaration.span == namespace.id.span)
        .map_or_else(
            || scoping.symbol_flags(symbol),
            |declaration| declaration.flags,
        );
    flags.contains(SymbolFlags::ValueModule) && !flags.contains(SymbolFlags::Ambient)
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

#[derive(Default)]
pub(super) struct Census<'a> {
    /// The variables and aliases a namespace exports, which TypeScript reads through its object.
    exported_variables: FxHashSet<SymbolId>,
    /// The object each enum and namespace body declares, by its scope.
    objects: FxHashMap<ScopeId, Object>,
    /// Per object declared more than once, the value names all its declarations give it.
    merged: FxHashMap<Object, FxHashSet<&'a str>>,
    /// The parameter of each namespace body that declares the namespace's own name inside.
    renamed: FxHashMap<ScopeId, String>,
}

impl<'a> Census<'a> {
    pub(super) fn new(scoping: &Scoping, program: &Program<'a>) -> Self {
        let mut reader = Reader {
            scoping,
            census: Census::default(),
            roots: FxHashMap::default(),
            members: FxHashMap::default(),
            declarations: FxHashMap::default(),
            namespaces: Vec::new(),
            enclosing: Vec::new(),
            exported: false,
        };
        reader.visit_program(program);
        let Reader {
            mut census,
            declarations,
            namespaces,
            ..
        } = reader;
        census
            .merged
            .retain(|object, _| declarations.get(object).is_some_and(|&n| n > 1));
        census.rename(scoping, program, &namespaces);
        census
    }

    pub(super) fn exports_variable(&self, symbol: SymbolId) -> bool {
        self.exported_variables.contains(&symbol)
    }

    /// The value names the other declarations of the enum or namespace whose body is `scope`
    /// give it, which TypeScript resolves before the scopes around it.
    pub(super) fn merged(&self, scope: ScopeId) -> Option<&FxHashSet<&'a str>> {
        self.merged.get(self.objects.get(&scope)?)
    }

    /// The parameter TypeScript names a namespace's body with, if not the namespace's name.
    pub(super) fn renamed(&self, scope: ScopeId) -> Option<&str> {
        self.renamed.get(&scope).map(String::as_str)
    }

    /// TypeScript's `generateNameForModuleOrEnum`: a namespace whose body declares a value of its
    /// own name gets `N_1`, the first such name no identifier in the file has. An enum declares
    /// no locals, so it keeps its name.
    fn rename(&mut self, scoping: &Scoping, program: &Program<'a>, namespaces: &[Namespace<'a>]) {
        let names: FxHashSet<&str> = namespaces.iter().map(|n| n.name).collect();
        if names.is_empty() {
            return;
        }
        let mut same_name: FxHashMap<&str, Vec<SymbolId>> = FxHashMap::default();
        for symbol in scoping.symbol_ids() {
            let name = scoping.symbol_name(symbol);
            let value = SymbolFlags::Value | SymbolFlags::Import;
            if names.contains(name) && scoping.symbol_flags(symbol).intersects(value) {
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
            let identifiers = identifiers.get_or_insert_with(|| {
                let mut collector = Identifiers::default();
                collector.visit_program(program);
                collector.names
            });
            let mut suffix = 1;
            let name = loop {
                let name = format!("{}_{suffix}", namespace.name);
                if !identifiers.contains(name.as_str()) && !generated.contains(&name) {
                    break name;
                }
                suffix += 1;
            };
            generated.insert(name.clone());
            self.renamed.insert(namespace.scope, name);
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

struct Reader<'s, 'a> {
    scoping: &'s Scoping,
    census: Census<'a>,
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
}

impl<'a> Reader<'_, 'a> {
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

    fn alias(&mut self, import: &TSImportEqualsDeclaration<'a>, names: &mut Vec<&'a str>) {
        if !import.import_kind.is_type() {
            self.census
                .exported_variables
                .extend(import.id.symbol_id.get());
            names.push(import.id.name.as_str());
        }
    }
}

impl<'a> Visit<'a> for Reader<'_, 'a> {
    fn visit_ts_namespace_declaration(&mut self, it: &TSNamespaceDeclaration<'a>) {
        if it.declare || !emits(self.scoping, it) {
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
                let Statement::ExportDeclaration(export) = statement else {
                    continue;
                };
                match &export.declaration {
                    Declaration::VariableDeclaration(variables) => {
                        for declarator in &variables.declarations {
                            for id in declarator.id.get_binding_identifiers() {
                                self.census.exported_variables.extend(id.symbol_id.get());
                                names.push(id.name.as_str());
                            }
                        }
                    }
                    Declaration::TSImportEqualsDeclaration(import) => {
                        self.alias(import, &mut names);
                    }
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
}

/// Every name the file spells, TypeScript's `sourceFile.identifiers`.
#[derive(Default)]
struct Identifiers<'a> {
    names: FxHashSet<&'a str>,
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
