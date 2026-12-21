use oxc_ast::AstKind;
use oxc_ast::ast::{
    AssignmentOperator, BindingIdentifier, Expression, FormalParameters, ObjectMethodKind,
    Statement, TSNamespaceDeclarationBody,
};
use oxc_semantic::{NodeId, ReferenceId, ScopeId, SymbolId};
use oxc_span::GetSpan;
use rsvelte_kernel::source::positions::Span;
use rsvelte_lint_runner::rule::Reporter;
use rsvelte_typescript_semantic::semantic::Semantic;
use rsvelte_typescript_tree::document_span;
use rustc_hash::FxHashSet;

use super::{Facts, Use, identifier_range};

mod ignored;
mod options;
mod typescript_eslint;
use ignored::{Filtered, described_by_declaration, filter};
use options::IgnorePattern;
pub use options::NoUnusedVariablesOptions;
use typescript_eslint::{
    declarations, is_import, is_type_query_or_predicate, is_used_as_typescript_eslint, marked_used,
};

/// Which upstream rule [`no_unused_variables`] follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// `ESLint`'s core rule over typescript-eslint's scope analysis, which reports types, enum
    /// members and the parameters of a signature like any variable.
    Core,
    /// `@typescript-eslint/no-unused-vars`, which treats what TypeScript requires to be declared
    /// as used and does not count a `typeof` or a type predicate as a use.
    TypeScriptEslint,
}

/// `no-unused-vars` with `options`.
///
/// `reads` are references a host resolves to a symbol as plain reads, such as Svelte's `$store`.
/// `body` is the scope of a function a host declares outside JavaScript, such as a Svelte
/// snippet, inside which a reference to it is a self-reference. `assigned` names the symbols a
/// host assigns where it declares them, such as a Svelte `let:` name under a default value.
#[expect(
    clippy::too_many_arguments,
    reason = "the rule's dialect and options, and the host's facts"
)]
pub fn no_unused_variables<'r>(
    semantic: &Semantic,
    dialect: Dialect,
    options: &NoUnusedVariablesOptions,
    considered: impl Fn(SymbolId) -> bool,
    reads: impl Fn(SymbolId) -> &'r [ReferenceId],
    body: impl Fn(SymbolId) -> Option<ScopeId>,
    assigned: impl Fn(SymbolId) -> bool,
    reporter: &mut Reporter<'_>,
) {
    let f = Facts::new(semantic);
    let typescript = dialect == Dialect::TypeScriptEslint;
    let marked = if typescript {
        marked_used(&f)
    } else {
        FxHashSet::default()
    };
    let mut uses = Vec::new();
    for symbol in f.scoping.symbol_ids() {
        if !considered(symbol) {
            continue;
        }
        let declaration = f.declaration(symbol);
        match f.kind(declaration) {
            // A function expression's own name.
            AstKind::Function(function) if function.is_expression() => continue,
            // A class expression's own name, which `ESLint` keeps in the class's scope.
            AstKind::Class(class) if class.is_expression() => continue,
            // typescript-eslint's `A.B.C` is one qualified name, which declares nothing.
            AstKind::TSNamespaceDeclaration(namespace)
                if matches!(
                    namespace.body,
                    TSNamespaceDeclarationBody::TSNamespaceDeclaration(_)
                ) || f.parent(declaration).is_some_and(|parent| {
                    matches!(f.kind(parent), AstKind::TSNamespaceDeclaration(_))
                }) =>
            {
                continue;
            }
            AstKind::FormalParameter(_) | AstKind::FormalParameterRest(_)
                if is_setter_parameter(&f, declaration) =>
            {
                continue;
            }
            _ => {}
        }
        let described = match filter(&f, options, symbol, declaration, &marked) {
            Filtered::Kept => None,
            Filtered::Skipped => continue,
            Filtered::Ignored(described) => Some(described),
        };
        if described.is_none() && marked.contains(&symbol) {
            continue;
        }
        f.uses(symbol, &mut uses);
        let extra = reads(symbol);
        if !extra.is_empty() {
            uses.extend(extra.iter().map(|&id| {
                let reference = f.scoping.get_reference(id);
                let node = reference.node_id();
                Use {
                    node,
                    span: f.span(node),
                    read: true,
                    write: false,
                    typed: false,
                    scope: reference.scope_id(),
                }
            }));
            uses.sort_by_key(|u| u.span.start);
        }
        if let Some(body) = body(symbol) {
            // `isSelfReference` over the host's function.
            uses.retain(|u| !f.scoping.scope_ancestors(u.scope).any(|s| s == body));
        }
        let kept = marked.contains(&symbol)
            || if typescript {
                is_used_as_typescript_eslint(&f, symbol, &declarations(&f, symbol), &uses)
                    || declarations(&f, symbol).any(|d| is_exported(&f, d))
            } else {
                is_used(&f, symbol, declaration, &uses) || is_exported(&f, declaration)
            };
        match described {
            None if !kept => {
                let unused = Unused {
                    typescript,
                    assigned: assigned(symbol),
                    allowed: described_by_declaration(&f, options, symbol, declaration).of(options),
                };
                report(&f, symbol, &uses, &unused, reporter);
            }
            // typescript-eslint marks an enum member used whether or not it is.
            Some(described)
                if kept
                    && options.report_used_ignore_pattern
                    && !matches!(f.kind(declaration), AstKind::TSEnumMember(_)) =>
            {
                report_used_ignored(&f, symbol, &uses, described.of(options), reporter);
            }
            _ => {}
        }
    }
    if !typescript {
        // typescript-eslint treats a `this` parameter as used.
        report_this_parameters(&f, reporter);
    }
}

/// `ESLint`'s core rule over typescript-eslint's scope analysis, where a `this` parameter is a
/// variable that never has a reference.
fn report_this_parameters(f: &Facts<'_>, reporter: &mut Reporter<'_>) {
    for node in f.nodes.iter() {
        let this = match node.kind() {
            AstKind::Function(function)
                if function.this_param.is_some()
                    && !(function.body.is_some() && any_parameter_used(f, &function.params)) =>
            {
                &function.this_param
            }
            // A signature has no body, so `after-used` never spares its parameters.
            AstKind::TSFunctionType(signature) => &signature.this_param,
            AstKind::TSMethodSignature(signature) => &signature.this_param,
            AstKind::TSCallSignatureDeclaration(signature) => &signature.this_param,
            _ => continue,
        };
        if let Some(this) = this {
            reporter.range(
                "'this' is defined but never used.",
                document_span(this.span),
            );
        }
    }
}

/// How [`report`] words an unused name.
struct Unused<'o> {
    typescript: bool,
    /// The host assigns the name where it declares it.
    assigned: bool,
    /// The kind of name and the pattern that would have allowed it.
    allowed: (&'static str, Option<&'o IgnorePattern>),
}

/// Reports `symbol` as unused, where typescript-eslint skips an import only `typeof` reads.
fn report(
    f: &Facts<'_>,
    symbol: SymbolId,
    uses: &[Use],
    unused: &Unused<'_>,
    reporter: &mut Reporter<'_>,
) {
    let typescript = unused.typescript;
    let only_as_type = typescript && uses.iter().any(|u| is_type_query_or_predicate(f, u.node));
    if only_as_type && is_import(f.kind(f.declaration(symbol))) {
        return;
    }
    let action = if unused.assigned || uses.iter().any(|u| u.write) {
        "assigned a value"
    } else {
        "defined"
    };
    let name = f.scoping.symbol_name(symbol);
    let suffix = allowed_suffix(unused.allowed);
    let message = if only_as_type {
        format!("'{name}' is {action} but only used as a type{suffix}.")
    } else {
        format!("'{name}' is {action} but never used{suffix}.")
    };
    reporter.range(message, report_range(f, symbol, uses, typescript));
}

/// `reportUsedIgnorePattern`: a used name that a pattern says is unused.
fn report_used_ignored(
    f: &Facts<'_>,
    symbol: SymbolId,
    uses: &[Use],
    (kind, pattern): (&'static str, Option<&IgnorePattern>),
    reporter: &mut Reporter<'_>,
) {
    let name = f.scoping.symbol_name(symbol);
    let suffix = pattern.map_or_else(String::new, |p| {
        format!(". Used {kind} must not match {}", p.display())
    });
    reporter.range(
        format!("'{name}' is marked as ignored but is used{suffix}."),
        report_range(f, symbol, uses, true),
    );
}

/// `. Allowed unused args must match /^_/u`, when a pattern applies.
fn allowed_suffix((kind, pattern): (&'static str, Option<&IgnorePattern>)) -> String {
    pattern.map_or_else(String::new, |p| {
        format!(". Allowed unused {kind} must match {}", p.display())
    })
}

/// At the last write from the name's own function, or at its declaration.
fn report_range(f: &Facts<'_>, symbol: SymbolId, uses: &[Use], typescript: bool) -> Span {
    let variable_scope = f.variable_scope(f.scoping.symbol_scope_id(symbol));
    let at = uses
        .iter()
        .rfind(|u| u.write && f.variable_scope(u.scope) == variable_scope)
        .map_or_else(|| f.scoping.symbol_span(symbol), |u| u.span);
    if typescript {
        // typescript-eslint's location spans the name alone.
        let name = f.scoping.symbol_name(symbol);
        document_span(oxc_span::Span::sized(at.start, name.len() as u32))
    } else {
        identifier_range(f, symbol, at)
    }
}

/// Whether a name a parameter list declares has a reference.
fn any_parameter_used(f: &Facts<'_>, parameters: &FormalParameters<'_>) -> bool {
    let mut unused = |identifier: &BindingIdentifier<'_>| {
        identifier
            .symbol_id
            .get()
            .is_none_or(|s| f.scoping.get_resolved_reference_ids(s).is_empty())
    };
    let mut patterns = parameters
        .items
        .iter()
        .map(|item| &item.pattern)
        .chain(parameters.rest.as_ref().map(|rest| &rest.rest.argument));
    !patterns.all(|pattern| pattern.all_binding_identifiers(&mut unused))
}

/// The function a parameter belongs to, through its parameter list.
pub(super) fn parameter_function(f: &Facts<'_>, parameter: NodeId) -> Option<NodeId> {
    let list = f.parent(parameter)?;
    if matches!(f.kind(list), AstKind::FormalParameters(_)) {
        f.parent(list)
    } else {
        None
    }
}

/// A setter's parameter is required, so `ESLint` never reports it.
fn is_setter_parameter(f: &Facts<'_>, parameter: NodeId) -> bool {
    parameter_function(f, parameter)
        .and_then(|function| f.parent(function))
        .is_some_and(|owner| match f.kind(owner) {
            AstKind::MethodDefinition(method) => method.kind.is_set(),
            AstKind::ObjectMethodProperty(property) => property.kind == ObjectMethodKind::Set,
            _ => false,
        })
}

fn is_exported(f: &Facts<'_>, declaration: NodeId) -> bool {
    let owner = match f.kind(declaration) {
        AstKind::VariableDeclarator(_) => f.parent(declaration),
        _ => Some(declaration),
    };
    owner.and_then(|o| f.parent(o)).is_some_and(|p| {
        matches!(
            f.kind(p),
            AstKind::ExportDeclaration(_) | AstKind::ExportDefaultDeclaration(_)
        )
    })
}

/// The function a name refers to when it is one: a function declaration, or a declarator whose
/// initializer is a function.
fn function_definition(f: &Facts<'_>, declaration: NodeId) -> Option<NodeId> {
    match f.kind(declaration) {
        AstKind::Function(_) => Some(declaration),
        AstKind::VariableDeclarator(declarator) => {
            match declarator.init.as_ref()?.without_parentheses() {
                Expression::FunctionExpression(function) => Some(function.node_id.get()),
                Expression::ArrowFunctionExpression(arrow) => Some(arrow.node_id.get()),
                _ => None,
            }
        }
        _ => None,
    }
}

fn is_used(f: &Facts<'_>, symbol: SymbolId, declaration: NodeId, uses: &[Use]) -> bool {
    // eslint-scope declares a class's name again in the class's scope, so a reference from inside
    // the class reads that variable instead.
    let own_class = matches!(f.kind(declaration), AstKind::Class(_)).then_some(declaration);
    let inside_class = |node: NodeId| {
        own_class.is_some_and(|class| f.nodes.ancestor_ids(node).any(|a| a == class))
    };
    let typed = f
        .scoping
        .get_resolved_reference_ids(symbol)
        .iter()
        .any(|&id| {
            let reference = f.scoping.get_reference(id);
            let flags = reference.flags();
            (flags.is_type() || flags.is_value_as_type()) && !inside_class(reference.node_id())
        });
    if typed || f.qualified.contains(&symbol) {
        return true;
    }
    let function = function_definition(f, declaration);
    let declaration_scope = f.scoping.symbol_scope_id(symbol);
    let mut rhs = None;
    uses.iter().filter(|u| !inside_class(u.node)).any(|u| {
        let for_itself = is_read_for_itself(f, u, rhs);
        rhs = rhs_node(f, u, rhs, declaration_scope);
        is_for_in_of_reference(f, u)
            || (u.read
                && !for_itself
                && !function.is_some_and(|func| is_self_reference(f, u, func)))
    })
}

/// `isSelfReference`: the reference is inside the function the name refers to.
fn is_self_reference(f: &Facts<'_>, u: &Use, function: NodeId) -> bool {
    f.nodes.ancestor_ids(u.node).any(|a| a == function)
}

/// `isForInOfRef`: the name is written by a `for…in`/`for…of` head whose body only returns.
fn is_for_in_of_reference(f: &Facts<'_>, u: &Use) -> bool {
    if !u.write {
        return false;
    }
    let Some(mut target) = f.parent(u.node) else {
        return false;
    };
    if matches!(f.kind(target), AstKind::VariableDeclarator(_)) {
        let Some(above) = f.parent(target).and_then(|d| f.parent(d)) else {
            return false;
        };
        target = above;
    }
    let body = match f.kind(target) {
        AstKind::ForInStatement(s) => &s.body,
        AstKind::ForOfStatement(s) => &s.body,
        _ => return false,
    };
    let first = match body {
        Statement::BlockStatement(block) => block.body.first(),
        statement => Some(statement),
    };
    matches!(first, Some(Statement::ReturnStatement(_)))
}

fn is_unused_expression(f: &Facts<'_>, node: NodeId) -> bool {
    let Some(parent) = f.parent_past_parentheses(node) else {
        return false;
    };
    match f.kind(parent) {
        AstKind::ExpressionStatement(_) => true,
        AstKind::SequenceExpression(sequence) => {
            sequence.expressions.last().map(GetSpan::span) != Some(f.span(node))
                || is_unused_expression(f, parent)
        }
        _ => false,
    }
}

/// `getRhsNode`.
fn rhs_node(
    f: &Facts<'_>,
    u: &Use,
    previous: Option<NodeId>,
    declaration_scope: ScopeId,
) -> Option<NodeId> {
    let can_be_used_later = f.variable_scope(u.scope) != f.variable_scope(declaration_scope);
    if let Some(p) = previous
        && f.inside(u.span, p)
    {
        return Some(p);
    }
    let parent = f.parent(u.node)?;
    match f.kind(parent) {
        AstKind::AssignmentExpression(assignment)
            if assignment.left.span() == u.span
                && is_unused_expression(f, parent)
                && !can_be_used_later =>
        {
            Some(assignment.right.without_parentheses().node_id())
        }
        _ => None,
    }
}

/// `isReadForItself`.
fn is_read_for_itself(f: &Facts<'_>, u: &Use, rhs: Option<NodeId>) -> bool {
    if !u.read {
        return false;
    }
    let self_update = f.parent(u.node).is_some_and(|parent| match f.kind(parent) {
        AstKind::AssignmentExpression(assignment) => {
            assignment.left.span() == u.span
                && is_unused_expression(f, parent)
                && !matches!(
                    assignment.operator,
                    AssignmentOperator::LogicalOr
                        | AssignmentOperator::LogicalAnd
                        | AssignmentOperator::LogicalNullish
                )
        }
        AstKind::UpdateExpression(_) => is_unused_expression(f, parent),
        _ => false,
    });
    self_update
        || rhs
            .is_some_and(|rhs| f.inside(u.span, rhs) && !is_inside_of_storable_function(f, u, rhs))
}

fn is_inside_of_storable_function(f: &Facts<'_>, u: &Use, rhs: NodeId) -> bool {
    f.nodes
        .ancestor_ids(u.node)
        .find(|&a| f.kind(a).is_function_like())
        .is_some_and(|function| {
            f.inside(f.span(function), rhs) && is_storable_function(f, function, rhs)
        })
}

fn is_storable_function(f: &Facts<'_>, function: NodeId, rhs: NodeId) -> bool {
    let mut node = function;
    let mut parent = f.parent(function);
    while let Some(p) = parent.filter(|&p| f.inside(f.span(p), rhs)) {
        match f.kind(p) {
            AstKind::ParenthesizedExpression(_) => {
                parent = f.parent(p);
                continue;
            }
            AstKind::SequenceExpression(sequence) => {
                if sequence.expressions.last().map(GetSpan::span) != Some(f.span(node)) {
                    return false;
                }
            }
            AstKind::CallExpression(call) => return call.callee.span() != f.span(node),
            AstKind::NewExpression(new) => return new.callee.span() != f.span(node),
            AstKind::AssignmentExpression(_) => return true,
            kind if kind.is_statement() || kind.is_declaration() => return true,
            _ => {}
        }
        node = p;
        parent = f.parent(p);
    }
    false
}
