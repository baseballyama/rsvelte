//! Upstream's `declaration_duplicate` for what the template declares and for the instance's
//! imports, which its scopes see where oxc's do not.

use oxc_ast::ast::{Declaration, ImportDeclarationSpecifier, Statement};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::compiler_syntax_tree::{AttributeValue, NodeKind};
use rsvelte_svelte_semantic::resolve::{Resolution, TemplateScope};
use rsvelte_svelte_semantic::warnings::{Raised, Section};
use rsvelte_typescript_tree::{document_span, node_span};

use super::{raised_in_scopes_of, raised_in_walk_of};
use crate::input::CompileInput;
use crate::lower::error;

/// Each duplicate with when upstream raises it, as it builds the scopes.
pub(super) fn duplicates(input: &CompileInput<'_>, res: &Resolution) -> Vec<(Raised, Diagnostic)> {
    let mut out = Vec::new();
    instance_imports(input, res, &mut out);
    template(input, res, &mut out);
    block_patterns(input, res, &mut out);
    lets(input, res, &mut out);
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
    let imported = |name: &str| {
        (javascript.get_program(module).body.iter()).any(|s| match s {
            Statement::ImportDeclaration(import) => {
                (import.specifiers.iter().flatten()).any(|specifier| specifier.local().name == name)
            }
            _ => false,
        })
    };
    let declarators = (javascript.get_program(instance).body.iter())
        .filter_map(|s| match s {
            Statement::VariableDeclaration(declaration) => Some(&**declaration),
            Statement::ExportDeclaration(export) => match &export.declaration {
                Declaration::VariableDeclaration(declaration) => Some(&**declaration),
                _ => None,
            },
            _ => None,
        })
        .flat_map(|declaration| &declaration.declarations);
    let declarator = declarators.into_iter().find(|d| {
        let mut conflict = false;
        crate::lower::paths::bound_names(&d.id, false, &mut |id, _| {
            conflict |= imported(&id.name);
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
    let imports = (javascript.get_program(instance).body.iter()).filter_map(|s| match s {
        // Types are erased before upstream builds its scopes.
        Statement::ImportDeclaration(import) if !import.import_kind.is_type() => {
            import.specifiers.as_ref()
        }
        _ => None,
    });
    for specifier in imports.flatten() {
        let local = match specifier {
            ImportDeclarationSpecifier::ImportSpecifier(s) if s.import_kind.is_type() => continue,
            ImportDeclarationSpecifier::ImportSpecifier(s) => &s.local,
            ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => &s.local,
            ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => &s.local,
        };
        // The scope holds what the instance imports too.
        let other = scoping.get_binding(module_scope, local.name.as_str().into());
        if other.is_some_and(|other| {
            let span = scoping.symbol_span(other);
            module.span.start <= span.start && span.end <= module.span.end
        }) {
            out.push(raised(Section::Instance, &local.name, local.span));
        }
    }
}

/// A name a `{@const}`, `{let}` or `{const}` declares again in its fragment, or that its block
/// already declares: a context, a value, a parameter or a `let:` name; at the top, a name of the
/// instance. Also an `each` block's index that repeats a name of its context, which upstream
/// declares in the same scope and reports without a position, so this one names the index.
fn template(input: &CompileInput<'_>, res: &Resolution, out: &mut Vec<(Raised, Diagnostic)>) {
    let tree = input.component.compiler_syntax_tree;
    let javascript = input.component.javascript;
    let scoping = res.scoping();
    for node in &tree.nodes {
        let declaration = match &node.kind {
            NodeKind::Const { declaration } | NodeKind::Declaration { declaration } => *declaration,
            NodeKind::Each(each) => {
                let index = each.index.map(|index| javascript.get_pattern(index));
                let name = index.and_then(|index| index.pattern.get_binding_identifier());
                // oxc keeps the context's symbol for the name the index declares again.
                if let Some(name) = name
                    && (name.symbol_id.get()).is_some_and(|s| scoping.symbol_span(s) != name.span)
                {
                    out.push(raised(Section::Template, &name.name, name.span));
                }
                continue;
            }
            _ => continue,
        };
        let declaration = javascript.get_declaration(declaration);
        let names = (declaration.declarations.iter()).flat_map(|d| d.id.get_binding_identifiers());
        for name in names {
            let Some(symbol) = name.symbol_id.get() else {
                continue;
            };
            // oxc keeps the first declaration's symbol for a name declared again.
            if scoping.symbol_span(symbol) != name.span {
                out.push(raised(Section::Template, &name.name, name.span));
                continue;
            }
            let Some(block) = scoping.scope_parent_id(scoping.symbol_scope_id(symbol)) else {
                continue;
            };
            let Some(other) = scoping.get_binding(block, name.name.as_str().into()) else {
                continue;
            };
            let opened = |scope| res.template_scope(scope) == Some(block);
            let at = match node.parent {
                // A `{@const}` at the top is misplaced, which upstream's parser raises first.
                None if matches!(node.kind, NodeKind::Const { .. }) => None,
                None => (block == res.instance_scope()).then_some(name.span),
                Some(parent)
                    if opened(TemplateScope::Each(parent))
                        || opened(TemplateScope::Let(parent))
                        || opened(TemplateScope::Snippet(parent)) =>
                {
                    Some(name.span)
                }
                // Upstream declares the value after it walks the branch.
                Some(parent)
                    if opened(TemplateScope::Then(parent))
                        || opened(TemplateScope::Catch(parent)) =>
                {
                    Some(scoping.symbol_span(other))
                }
                Some(_) => None,
            };
            if let Some(at) = at {
                out.push(raised(Section::Template, &name.name, at));
            }
        }
    }
}

/// A name the pattern of an `{#each}` or an `{#await}` declares twice.
fn block_patterns(input: &CompileInput<'_>, res: &Resolution, out: &mut Vec<(Raised, Diagnostic)>) {
    for node in &input.component.compiler_syntax_tree.nodes {
        let patterns = match &node.kind {
            NodeKind::Each(each) => [each.context, None],
            NodeKind::Await(block) => [block.value, block.error],
            _ => continue,
        };
        for pattern in patterns.into_iter().flatten() {
            let pattern = &input.component.javascript.get_pattern(pattern).pattern;
            for name in pattern.get_binding_identifiers() {
                let again = (name.symbol_id.get())
                    .is_some_and(|symbol| res.scoping().symbol_span(symbol) != name.span);
                if again {
                    out.push(raised(Section::Template, &name.name, name.span));
                }
            }
        }
    }
}

/// A name two `let:` directives of one element declare, at the second: its identifier, or the
/// whole directive for a shorthand, which upstream names by the directive.
fn lets(input: &CompileInput<'_>, res: &Resolution, out: &mut Vec<(Raised, Diagnostic)>) {
    let tree = input.component.compiler_syntax_tree;
    let scoping = res.scoping();
    for (identifier, element) in tree.elements() {
        let Some(scope) = res.template_scope(TemplateScope::Let(identifier)) else {
            continue;
        };
        for (name, &symbol) in scoping.get_bindings(scope) {
            for again in scoping.symbol_redeclarations(symbol).iter().skip(1) {
                let at = document_span(again.span);
                let shorthand = tree.attributes(element.attributes).iter().find(|a| {
                    matches!(a.value, AttributeValue::Let(None))
                        && a.span.start_offset <= at.start_offset
                        && at.end_offset <= a.span.end_offset
                });
                let span = shorthand.map_or(at, |a| a.span);
                let message = format!("`{name}` has already been declared");
                out.push((
                    raised_in_scopes_of(Section::Template, span.start_offset),
                    error("declaration_duplicate", &message, span),
                ));
            }
        }
    }
}
