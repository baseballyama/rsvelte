//! The TypeScript that has a runtime value, which erasing types cannot compile.

use oxc_ast::ast::{
    AccessorProperty, ArrowFunctionExpression, Class, Declaration, Decorator, ExportDeclaration,
    ExportDefaultDeclaration, FormalParameter, Function, MethodDefinition, MethodDefinitionKind,
    Program, Statement, TSEnumDeclaration, TSExportAssignment, TSExternalModuleDeclaration,
    TSGlobalDeclaration, TSImportEqualsDeclaration, TSModuleBlock, TSModuleReference,
    TSNamespaceDeclaration, TSNamespaceDeclarationBody,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::Span;
use oxc_syntax::scope::ScopeFlags;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Enum,
    NamespaceWithValues,
    Decorator,
    Accessor,
    ParameterProperty,
    ImportEquals,
    ExportAssignment,
}

/// The first construct with a runtime value in `program`, in the order upstream's
/// `remove_typescript_nodes` meets them: a namespace's body before the namespace.
#[must_use]
pub fn first_runtime_feature(program: &Program<'_>) -> Option<(Feature, Span)> {
    find(program, Host::Printer, |_| true)
}

/// [`first_runtime_feature`] for a caller that lowers with [`crate::lower::lower`] and erases with
/// [`crate::strip::Strip`]: an enum, a namespace and an import equals in one are lowered as
/// TypeScript's emit does.
#[must_use]
pub fn first_erasure_feature(program: &Program<'_>) -> Option<(Feature, Span)> {
    find(program, Host::Erasure, |_| true)
}

/// [`first_runtime_feature`] among the features `wanted` keeps, as Svelte's
/// `remove_typescript_nodes` sees it: it keeps an import equals inside a namespace as a value, so
/// it refuses the namespace instead.
#[must_use]
pub fn first_svelte_runtime_feature_where(
    program: &Program<'_>,
    wanted: fn(Feature) -> bool,
) -> Option<(Feature, Span)> {
    find(program, Host::Svelte, wanted)
}

/// A function or a class in a component's template.
///
/// Svelte's `remove_typescript_nodes` walks the template as it walks the scripts, and every
/// feature it refuses is a statement or a class member, so only these can hold one there.
#[derive(Clone, Copy, Debug)]
pub enum TemplateBody<'p, 'a> {
    Function(&'p Function<'a>),
    Arrow(&'p ArrowFunctionExpression<'a>),
    Class(&'p Class<'a>),
}

/// [`first_svelte_runtime_feature_where`] in a function or a class of a component's template.
#[must_use]
pub fn first_svelte_template_feature_where(
    body: TemplateBody<'_, '_>,
    wanted: fn(Feature) -> bool,
) -> Option<(Feature, Span)> {
    let mut finder = Finder {
        found: None,
        host: Host::Svelte,
        namespaces: 0,
        body_aliases: Vec::new(),
        wanted,
    };
    match body {
        TemplateBody::Function(it) => finder.visit_function(it, ScopeFlags::Function),
        TemplateBody::Arrow(it) => finder.visit_arrow_function_expression(it),
        TemplateBody::Class(it) => finder.visit_class(it),
    }
    finder.found
}

/// What reads the program once the finder accepts it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Host {
    /// Svelte's `remove_typescript_nodes`, which refuses any enum.
    Svelte,
    /// [`crate::lower::lower`], then [`crate::strip::Strip`].
    Erasure,
    /// A printer that keeps what the program declares, ambient or not.
    Printer,
}

fn find(program: &Program<'_>, host: Host, wanted: fn(Feature) -> bool) -> Option<(Feature, Span)> {
    let mut finder = Finder {
        found: None,
        host,
        namespaces: 0,
        body_aliases: Vec::new(),
        wanted,
    };
    finder.visit_program(program);
    finder.found
}

struct Finder {
    found: Option<(Feature, Span)>,
    host: Host,
    /// How many namespace bodies the walk is in.
    namespaces: u32,
    /// Where the aliases the namespace bodies around the walk export start: one exported from a
    /// block below a body is a name of the namespace the lowering does not read through it.
    body_aliases: Vec<u32>,
    wanted: fn(Feature) -> bool,
}

impl Finder {
    fn found(&mut self, feature: Feature, span: Span) {
        if (self.wanted)(feature) {
            self.found.get_or_insert((feature, span));
        }
    }

    /// A namespace, module or global declaration at `span`: `walk` walks what it holds, and
    /// it is refused once that is walked if its block holds a value and the host does not lower
    /// it.
    fn namespace(
        &mut self,
        span: Span,
        block: Option<&TSModuleBlock<'_>>,
        walk: impl FnOnce(&mut Self),
    ) {
        let outer = self.body_aliases.len();
        let exported = (block.into_iter()).flat_map(|block| block.body.iter());
        self.body_aliases
            .extend(exported.filter_map(|statement| match statement {
                Statement::ExportDeclaration(export) if exports_alias(export) => {
                    Some(export.span.start)
                }
                _ => None,
            }));
        self.namespaces += 1;
        walk(self);
        self.namespaces -= 1;
        self.body_aliases.truncate(outer);
        let value = |s: &Statement<'_>| !crate::strip::is_type_only(s);
        if self.host != Host::Erasure && block.is_some_and(|block| block.body.iter().any(value)) {
            self.found(Feature::NamespaceWithValues, span);
        }
    }
}

impl<'a> Visit<'a> for Finder {
    fn visit_statement(&mut self, it: &Statement<'a>) {
        // Upstream's `remove_typescript_nodes` drops a `declare class` it does not export whole.
        let ambient_class = matches!(it, Statement::ClassDeclaration(class) if class.declare);
        if self.found.is_none() && !(ambient_class && self.host == Host::Svelte) {
            walk::walk_statement(self, it);
        }
    }

    fn visit_export_declaration(&mut self, it: &ExportDeclaration<'a>) {
        if self.namespaces > 0 && exports_alias(it) && !self.body_aliases.contains(&it.span.start) {
            self.found(Feature::ImportEquals, it.span);
        }
        if !crate::strip::exports_only_types(it) {
            walk::walk_export_declaration(self, it);
        }
    }

    // Upstream's visitor keeps a default export as it is, without visiting what it holds; the
    // erasure strips a default export's class as it strips any other.
    fn visit_export_default_declaration(&mut self, it: &ExportDefaultDeclaration<'a>) {
        if self.host == Host::Erasure {
            walk::walk_export_default_declaration(self, it);
        }
    }

    // Svelte's `remove_typescript_nodes` refuses any enum.
    fn visit_ts_enum_declaration(&mut self, it: &TSEnumDeclaration<'a>) {
        if self.host != Host::Erasure {
            self.found(Feature::Enum, it.span);
        }
    }

    // An ambient declaration holds no value once types are erased, but Svelte's
    // `remove_typescript_nodes` refuses one with a value like any namespace.
    fn visit_ts_namespace_declaration(&mut self, it: &TSNamespaceDeclaration<'a>) {
        if it.declare && self.host != Host::Svelte {
            return;
        }
        let block = match &it.body {
            TSNamespaceDeclarationBody::TSModuleBlock(block) => Some(&**block),
            TSNamespaceDeclarationBody::TSNamespaceDeclaration(_) => None,
        };
        self.namespace(it.span, block, |this| {
            walk::walk_ts_namespace_declaration(this, it);
        });
    }

    fn visit_ts_external_module_declaration(&mut self, it: &TSExternalModuleDeclaration<'a>) {
        if self.host == Host::Svelte {
            self.namespace(it.span, it.body.as_deref(), |this| {
                walk::walk_ts_external_module_declaration(this, it);
            });
        }
    }

    fn visit_ts_global_declaration(&mut self, it: &TSGlobalDeclaration<'a>) {
        if self.host == Host::Svelte {
            self.namespace(it.span, Some(&it.body), |this| {
                walk::walk_ts_global_declaration(this, it);
            });
        }
    }

    // TypeScript's emit keeps a decorator and an accessor as JavaScript has them.
    fn visit_decorator(&mut self, it: &Decorator<'a>) {
        if self.host != Host::Erasure {
            self.found(Feature::Decorator, it.span);
        }
    }

    // A `declare` accessor is an error TypeScript's emit erases with the member.
    fn visit_accessor_property(&mut self, it: &AccessorProperty<'a>) {
        if self.host == Host::Erasure {
            return;
        }
        // Upstream's own stripping refuses an accessor, ambient or not.
        if !it.declare || self.host == Host::Svelte {
            self.found(Feature::Accessor, it.span);
        }
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        let constructor = it.kind == MethodDefinitionKind::Constructor
            || (self.host == Host::Erasure && crate::strip::constructor::read_as_constructor(it));
        // Svelte refuses only `readonly` and an accessibility, and strips `override`; the erasure
        // would drop the property that any of them declares.
        let host = self.host;
        let property = |p: &&FormalParameter<'_>| match host {
            Host::Svelte => p.readonly || p.accessibility.is_some(),
            Host::Erasure | Host::Printer => p.has_modifier(),
        };
        if constructor && let Some(parameter) = (it.value.params.items.iter()).find(property) {
            self.found(Feature::ParameterProperty, parameter.span);
        }
        walk::walk_method_definition(self, it);
    }

    fn visit_ts_import_equals_declaration(&mut self, it: &TSImportEqualsDeclaration<'a>) {
        // Svelte keeps it as a value, so the namespace around it is what it refuses, and the
        // lowering writes it in its namespace.
        if self.host != Host::Printer && self.namespaces > 0 {
            return;
        }
        self.found(Feature::ImportEquals, it.span);
    }

    fn visit_ts_export_assignment(&mut self, it: &TSExportAssignment<'a>) {
        self.found(Feature::ExportAssignment, it.span);
    }
}

/// Whether `export` exports an alias of a name that has a value.
fn exports_alias(export: &ExportDeclaration<'_>) -> bool {
    matches!(&export.declaration, Declaration::TSImportEqualsDeclaration(import)
        if !import.import_kind.is_type()
            && !matches!(import.module_reference, TSModuleReference::ExternalModuleReference(_)))
}
