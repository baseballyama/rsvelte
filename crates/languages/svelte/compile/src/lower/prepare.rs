use oxc_ast::AstKind;
use oxc_semantic::{ReferenceId, SymbolId};
use oxc_syntax::scope::ScopeFlags;
use oxc_syntax::symbol::SymbolFlags;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Children, CompilerNodeIdentifier, CompilerSyntaxTree, NodeKind,
};
use rsvelte_svelte_semantic::resolve::Resolution;
use rustc_hash::{FxHashMap, FxHashSet};

use super::validation::{Unit, check_runes};
use super::{Builder, Prepared, names, script};
use crate::input::Target;

/// The scripts, lowered, and the statements of theirs that the server removes, in source order.
pub(super) fn prepare<'c, 'o>(
    facts: super::LoweringFacts<'c, 'o>,
    target: Target,
    b: &Builder<'o>,
    tracker: &super::dev::Tracker<'_>,
) -> Result<(Prepared<'c, 'o>, Vec<oxc_span::Span>), Diagnostic> {
    let input = facts.input;
    let res = facts.res;
    let custom_element = facts.validated.custom_element.as_ref();
    let javascript = input.component.javascript;
    check_runes(
        input,
        res,
        Unit::Component,
        (target, facts.development.dev),
        custom_element.is_some(),
    )?;
    super::unsupported_syntax::refuse_for_target(input, target)?;
    let mut names = names(res);
    let each_index = each_index_names(input.component.compiler_syntax_tree, &mut names);
    let waits =
        super::suspension::Waits::new(input, res, facts.validated.instance_body.as_deref(), &names);
    let binding_groups = super::binding_groups::binding_groups(
        input.component.compiler_syntax_tree,
        javascript,
        input.component.source_text,
        res,
        &names,
    );
    let component_name = names.generate(&facts.identity.name);
    let mut module = Vec::new();
    let mut hoisted = Vec::new();
    let mut rewrite = script::ScriptRewrite {
        accessors: custom_element.is_some(),
        stores: &facts.validated.stores,
        names: Some(&names),
        experimental_async: input.experimental_async,
        dev: facts.development.dev,
        tracker: Some(tracker),
        ..script::ScriptRewrite::new(b, target, res, Unit::Component)
    };
    if let Some(program) = input.component.module {
        let statements = script::lower_script(
            &mut rewrite,
            javascript.get_program(program),
            &mut module,
            &names,
            script::ScriptContext::Module,
        )?;
        module.extend(statements);
    }
    let mut exports = Vec::new();
    let instance = match input.component.instance {
        Some(program) => script::lower_script(
            &mut rewrite,
            javascript.get_program(program),
            &mut hoisted,
            &names,
            script::ScriptContext::Instance {
                exports: &mut exports,
                body: facts.validated.instance_body.as_deref(),
            },
        )?,
        None => Vec::new(),
    };
    let mut removed = std::mem::take(&mut rewrite.removed);
    removed.sort_unstable_by_key(|statement| statement.start);
    let props_id = input
        .component
        .instance
        .and_then(|program| script::props_id(javascript.get_program(program), res));
    let prepared = Prepared {
        names,
        each_index,
        binding_groups,
        waits,
        module,
        hoisted,
        instance,
        props_id,
        exports,
        custom_element,
        component_name,
    };
    Ok((prepared, removed))
}

/// The names the source declares or reads, which a generated name avoids.
pub(super) fn names(res: &Resolution) -> names::Names<'_> {
    let scoping = res.scoping();
    let reads_value = |references: &[ReferenceId]| {
        (references.iter()).any(|&r| scoping.get_reference(r).flags().is_value())
    };
    let mut referenced: FxHashSet<&str> = (scoping.root_unresolved_references().iter())
        .filter(|(_, references)| reads_value(references))
        .map(|(name, _)| name.as_str())
        .collect();
    // A name is ambient only in a `declare` declaration or inside one, which oxc flags.
    let any_ambient = (scoping.symbol_ids())
        .any(|symbol| scoping.symbol_flags(symbol).contains(SymbolFlags::Ambient));
    let mut declared = FxHashSet::default();
    for symbol in scoping.symbol_ids() {
        let flags = scoping.symbol_flags(symbol);
        if !flags.intersects(SymbolFlags::Value | SymbolFlags::Import) {
            continue;
        }
        let name = scoping.symbol_name(symbol);
        if any_ambient && ambient(res, symbol) {
            // With its ambient declaration erased, a name the code reads is a global to upstream.
            if reads_value(scoping.get_resolved_reference_ids(symbol)) {
                referenced.insert(name);
            }
        } else if !declared_in_type(res, symbol) {
            // Upstream erases types before it builds scopes, so a type's name is free.
            declared.insert(name);
        }
    }
    names::Names::new(declared, referenced)
}

/// Each `{#each}`'s `$$index` name. Upstream takes them from `scope.root.unique` while it builds
/// the scopes, before any transform: the collection, then the fallback, then the body, then the
/// block itself.
fn each_index_names(
    compiler_syntax_tree: &CompilerSyntaxTree,
    names: &mut names::Names<'_>,
) -> FxHashMap<CompilerNodeIdentifier, String> {
    fn walk(
        compiler_syntax_tree: &CompilerSyntaxTree,
        list: Children,
        names: &mut names::Names<'_>,
        out: &mut FxHashMap<CompilerNodeIdentifier, String>,
    ) {
        for &identifier in compiler_syntax_tree.children(list) {
            if let NodeKind::Each(each) = &compiler_syntax_tree.node(identifier).kind {
                if let Some(f) = each.fallback {
                    walk(compiler_syntax_tree, f, names, out);
                }
                walk(compiler_syntax_tree, each.body, names, out);
                out.insert(identifier, names.unique("$$index"));
                continue;
            }
            for c in compiler_syntax_tree.child_lists(identifier) {
                walk(compiler_syntax_tree, c, names, out);
            }
        }
    }
    let mut out = FxHashMap::default();
    walk(
        compiler_syntax_tree,
        compiler_syntax_tree.root,
        names,
        &mut out,
    );
    out
}

/// A name an ambient declaration declares, such as `declare class`, which erasing types removes
/// with the declaration.
fn ambient(res: &Resolution, symbol: SymbolId) -> bool {
    let scoping = res.scoping();
    if scoping.symbol_flags(symbol).contains(SymbolFlags::Ambient) {
        return true;
    }
    // A name declared without `declare` is ambient only inside an ambient enum or namespace,
    // never in the top scope or a function's.
    let scope = scoping.scope_flags(scoping.symbol_scope_id(symbol));
    if scope.intersects(ScopeFlags::Top | ScopeFlags::Function) {
        return false;
    }
    let nodes = res.semantic().nodes();
    let declaration = scoping.symbol_declaration(symbol);
    for kind in std::iter::once(nodes.kind(declaration)).chain(nodes.ancestor_kinds(declaration)) {
        match kind {
            AstKind::VariableDeclaration(it) if it.declare => return true,
            AstKind::Class(it) if it.declare => return true,
            AstKind::Function(it) if it.declare => return true,
            AstKind::TSEnumDeclaration(it) if it.declare => return true,
            AstKind::TSNamespaceDeclaration(it) if it.declare => return true,
            AstKind::TSGlobalDeclaration(_) => return true,
            // An ambient declaration holds no body, so a name inside one is not in one.
            AstKind::Function(_)
            | AstKind::ArrowFunctionExpression(_)
            | AstKind::StaticBlock(_)
            | AstKind::Program(_) => return false,
            _ => {}
        }
    }
    false
}

/// A name a type declares, such as a function type's parameter, which erasing types removes.
fn declared_in_type(res: &Resolution, symbol: SymbolId) -> bool {
    let scoping = res.scoping();
    let scope = scoping.get_node_id(scoping.symbol_scope_id(symbol));
    match res.semantic().nodes().kind(scope) {
        AstKind::TSFunctionType(_)
        | AstKind::TSConstructorType(_)
        | AstKind::TSMethodSignature(_)
        | AstKind::TSCallSignatureDeclaration(_)
        | AstKind::TSConstructSignatureDeclaration(_)
        | AstKind::TSMappedType(_)
        | AstKind::TSConditionalType(_) => true,
        AstKind::Function(f) => f.body.is_none(),
        _ => false,
    }
}
