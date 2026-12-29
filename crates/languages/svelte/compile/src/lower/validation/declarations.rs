//! Upstream's `declaration_duplicate` for what the template declares and for the instance's
//! imports, which its scopes see where oxc's do not.

use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingIdentifier, Declaration, ImportDeclarationSpecifier, Program, Statement,
};
use oxc_semantic::ScopeId;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    AttributeValue, CompilerNodeIdentifier, NodeKind,
};
use rsvelte_svelte_semantic::resolve::{Resolution, TemplateScope};
use rsvelte_svelte_semantic::warnings::{Raised, Section};
use rsvelte_typescript_tree::{document_span, node_span};
use rustc_hash::FxHashSet;

use super::{raised_in_scopes_of, raised_in_walk_of};
use crate::input::CompileInput;
use crate::lower::error;
use crate::lower::snippets::is_runtime;

/// Each duplicate with when upstream raises it, as it builds the scopes.
pub(super) fn duplicates(input: &CompileInput<'_>, res: &Resolution) -> Vec<(Raised, Diagnostic)> {
    let mut out = Vec::new();
    instance_imports(input, res, &mut out);
    redeclarations(input, res, &mut out);
    of_the_block(input, res, &mut out);
    out.extend(module_import_conflict(input));
    out
}

/// Upstream's `declaration_duplicate_module_import`, which its walk raises at an instance's
/// top-level variable that has the name of a module script's import.
fn module_import_conflict(input: &CompileInput<'_>) -> Option<(Raised, Diagnostic)> {
    let (Some(module), Some(instance)) = (input.component.module, input.component.instance) else {
        return None;
    };
    let javascript = input.component.javascript;
    let names: FxHashSet<_> = (imported(javascript.get_program(module)))
        .map(|local| local.name.as_str())
        .collect();
    let declarators = (javascript.get_program(instance).body.iter())
        .filter_map(|s| match s {
            Statement::VariableDeclaration(declaration) => Some(&**declaration),
            Statement::ExportDeclaration(export) => match &export.declaration {
                Declaration::VariableDeclaration(declaration) => Some(&**declaration),
                _ => None,
            },
            _ => None,
        })
        .filter(|declaration| !declaration.declare)
        .flat_map(|declaration| &declaration.declarations);
    let declarator = declarators.into_iter().find(|d| {
        let mut conflict = false;
        crate::lower::paths::bound_names(&d.id, false, &mut |id, _| {
            conflict |= names.contains(id.name.as_str());
        });
        conflict
    })?;
    let span = node_span(&declarator.id);
    let raised = raised_in_walk_of(Section::Instance, span.start_offset);
    let message =
        "Cannot declare a variable with the same name as an import from `<script module>`";
    Some((
        raised,
        error("declaration_duplicate_module_import", message, span),
    ))
}

fn raised(section: Section, name: &str, span: oxc_span::Span) -> (Raised, Diagnostic) {
    let span = document_span(span);
    let raised = raised_in_scopes_of(section, span.start_offset);
    let message = format!("`{name}` has already been declared");
    (raised, error("declaration_duplicate", &message, span))
}

/// The names `program` imports, but for types, which upstream erases before it builds its scopes.
fn imported<'a, 'b>(program: &'b Program<'a>) -> impl Iterator<Item = &'b BindingIdentifier<'a>> {
    (program.body.iter())
        .filter_map(|statement| match statement {
            Statement::ImportDeclaration(import) if !import.import_kind.is_type() => {
                import.specifiers.as_ref()
            }
            _ => None,
        })
        .flatten()
        .filter(|specifier| {
            !matches!(
                specifier,
                ImportDeclarationSpecifier::ImportSpecifier(it) if it.import_kind.is_type()
            )
        })
        .map(ImportDeclarationSpecifier::local)
}

/// Whether the instance's scope declares `name` for upstream, which declares an import in the
/// module's and erases a type.
pub(super) fn in_the_instance(input: &CompileInput<'_>, res: &Resolution, name: &str) -> bool {
    let scoping = res.scoping();
    input.component.instance.is_some()
        && (scoping.get_binding(res.instance_scope(), name.into())).is_some_and(|symbol| {
            let flags = scoping.symbol_flags(symbol);
            is_runtime(flags) && !flags.is_import()
        })
}

/// Whether `scope` is the one `element` opens for its `let:` names and its content declares its own
/// names in. Upstream gives the content of any other element a scope inside that one.
pub(super) fn is_component_let(
    input: &CompileInput<'_>,
    res: &Resolution,
    element: CompilerNodeIdentifier,
    scope: ScopeId,
) -> bool {
    let tree = input.component.compiler_syntax_tree;
    res.template_scope(TemplateScope::Let(element)) == Some(scope)
        && matches!(&tree.node(element).kind, NodeKind::Element(e) if e.kind.renders_component())
}

/// Upstream declares an instance's import in the module's scope.
fn instance_imports(
    input: &CompileInput<'_>,
    res: &Resolution,
    out: &mut Vec<(Raised, Diagnostic)>,
) {
    let (Some(module), Some(instance)) = (input.component.module, input.component.instance) else {
        return;
    };
    let javascript = input.component.javascript;
    let scoping = res.scoping();
    let module = javascript.get_program(module);
    let Some(module_scope) = module.scope_id.get() else {
        return;
    };
    for local in imported(javascript.get_program(instance)) {
        // The scope holds what the instance imports too.
        let other = scoping.get_binding(module_scope, local.name.as_str().into());
        if other.is_some_and(|other| {
            let flags = scoping.symbol_flags(other);
            is_runtime(flags)
                && !flags.is_function_scoped_declaration()
                && module.span.contains_inclusive(scoping.symbol_span(other))
        }) {
            out.push(raised(Section::Instance, &local.name, local.span));
        }
    }
}

/// The first name of each section declared again in the scope that has it. In a scope of the
/// template acorn sees none, and in a function's body it lets a function repeat a function.
fn redeclarations(input: &CompileInput<'_>, res: &Resolution, out: &mut Vec<(Raised, Diagnostic)>) {
    let nodes = res.semantic().nodes();
    let scoping = res.scoping();
    // A scope of the template has no JavaScript node of its own, so its node is the program.
    let of_the_template = |scope| {
        scope != scoping.root_scope_id()
            && scope != res.instance_scope()
            && matches!(nodes.kind(scoping.get_node_id(scope)), AstKind::Program(_))
    };
    let mut first: Vec<(Section, oxc_span::Span, &str)> = Vec::new();
    for symbol in scoping.symbol_ids() {
        let declarations = scoping.symbol_redeclarations(symbol);
        if declarations.is_empty() {
            continue;
        }
        let template = of_the_template(scoping.symbol_scope_id(symbol));
        // Each with whether it is a `var`, which upstream lets repeat a name and be repeated.
        let mut names: Vec<_> = (declarations.iter())
            .filter_map(|it| match nodes.kind(it.declaration) {
                _ if template => Some((it.span, false)),
                // Upstream takes an overload's signature out before it builds the scopes.
                AstKind::Function(function) => function.body.is_some().then_some((it.span, false)),
                AstKind::VariableDeclarator(_) => Some((it.span, true)),
                _ => None,
            })
            .collect();
        names.sort_unstable_by_key(|(span, _)| span.start);
        let again =
            (names.windows(2)).find_map(|pair| (!pair[0].1 && !pair[1].1).then(|| pair[1].0));
        let Some(again) = again else {
            continue;
        };
        let section = input.component.section(again.start);
        let name = scoping.symbol_name(symbol);
        match first.iter_mut().find(|(of, ..)| *of == section) {
            Some(first) if again.start < first.1.start => *first = (section, again, name),
            Some(_) => {}
            None => first.push((section, again, name)),
        }
    }
    for (section, span, name) in first {
        let span = shorthand_let(input, span).unwrap_or(span);
        out.push(raised(section, name, span));
    }
}

/// The directive whose shorthand declares the name at `name`, which upstream reports whole.
fn shorthand_let(input: &CompileInput<'_>, name: oxc_span::Span) -> Option<oxc_span::Span> {
    let tree = input.component.compiler_syntax_tree;
    (tree.elements())
        .flat_map(|(_, element)| tree.attributes(element.attributes))
        .filter(|a| matches!(a.value, AttributeValue::Let(None)))
        .map(|a| oxc_span::Span::new(a.span.start_offset, a.span.end_offset))
        .find(|directive| directive.contains_inclusive(name))
}

/// A name a `{@const}`, `{let}` or `{const}` declares that its block already declares: a context,
/// a value, a parameter or a `let:` name; at the top, a name of the instance.
fn of_the_block(input: &CompileInput<'_>, res: &Resolution, out: &mut Vec<(Raised, Diagnostic)>) {
    let tree = input.component.compiler_syntax_tree;
    let javascript = input.component.javascript;
    let scoping = res.scoping();
    for node in &tree.nodes {
        let (NodeKind::Const { declaration } | NodeKind::Declaration { declaration }) = node.kind
        else {
            continue;
        };
        let declaration = javascript.get_declaration(declaration);
        let names = (declaration.declarations.iter()).flat_map(|d| d.id.get_binding_identifiers());
        for name in names {
            let Some(symbol) = name.symbol_id.get() else {
                continue;
            };
            let Some(block) = scoping.scope_parent_id(scoping.symbol_scope_id(symbol)) else {
                continue;
            };
            let Some(other) = scoping.get_binding(block, name.name.as_str().into()) else {
                continue;
            };
            let opened = |scope| res.template_scope(scope) == Some(block);
            let here = (name.span.start, name.span);
            let found = match node.parent {
                // A `{@const}` at the top is misplaced, which upstream's parser raises first.
                None if matches!(node.kind, NodeKind::Const { .. }) => None,
                None => in_the_instance(input, res, &name.name).then_some(here),
                Some(parent)
                    if opened(TemplateScope::Each(parent))
                        || is_component_let(input, res, parent, block)
                        || opened(TemplateScope::Snippet(parent)) =>
                {
                    Some(here)
                }
                // Upstream declares the value after it walks the branch.
                Some(parent)
                    if opened(TemplateScope::Then(parent))
                        || opened(TemplateScope::Catch(parent)) =>
                {
                    let branch = tree.node(parent).span.end_offset - 1;
                    Some((branch, scoping.symbol_span(other)))
                }
                Some(_) => None,
            };
            if let Some((at, span)) = found {
                let (_, diagnostic) = raised(Section::Template, &name.name, span);
                out.push((raised_in_scopes_of(Section::Template, at), diagnostic));
            }
        }
    }
}
