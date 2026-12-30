//! A script's top-level statements: each is kept, hoisted, dropped or lowered for its rune.

use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{
    BindingIdentifier, Declaration, Expression, Program, Statement, VariableDeclaration,
    VariableDeclarator,
};
use oxc_ast_visit::VisitMut;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::resolve::{Resolution, is_derived_rune, is_state_rune};
use rsvelte_typescript_compile::strip::is_type_only;
use rsvelte_typescript_tree::node_span;

use super::statements::{Inspect, declares_nothing, inspect, inspects_with, removed_on_server};
use super::steps::{Part, Steps};
use super::{Export, ScriptRewrite, declarators, exports, props};
use crate::input::Target;
use crate::lower::blockers::InstanceBody;
use crate::lower::names::Names;
use crate::lower::{Builder, unsupported};

/// Which script is lowered; the instance's exports are collected while it is.
pub(in crate::lower) enum ScriptContext<'e, 't> {
    Instance {
        exports: &'e mut Vec<Export<'t>>,
        /// How the script runs around its top-level `await`s.
        body: Option<&'e InstanceBody>,
    },
    Module,
    /// A `.svelte.js` module, which keeps its imports where they are and its types for
    /// TypeScript's emit.
    File,
}

/// Upstream `analysis.props_id`: the identifier `const id = $props.id()` declares.
pub(in crate::lower) fn props_id<'t>(
    program: &'t Program<'t>,
    res: &Resolution,
) -> Option<&'t BindingIdentifier<'t>> {
    program.body.iter().find_map(|statement| {
        let d = match statement {
            Statement::VariableDeclaration(d) => d,
            Statement::ExportDeclaration(export) => match &export.declaration {
                Declaration::VariableDeclaration(d) => d,
                _ => return None,
            },
            _ => return None,
        };
        d.declarations.iter().find_map(|d| {
            let init = d.init.as_ref()?;
            (res.rune(init)?.0 == "$props.id")
                .then(|| d.id.get_binding_identifier())
                .flatten()
        })
    })
}

/// Script statements share rune lowering; imports go to `hoisted`.
///
/// # Errors
///
/// An `unsupported` [`Diagnostic`] for an export the instance script cannot lower, and
/// upstream's errors for the exports it can.
pub(in crate::lower) fn lower_script<'t, 'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    program: &'t Program<'t>,
    hoisted: &mut Vec<Statement<'o>>,
    names: &Names<'_>,
    mut context: ScriptContext<'_, 't>,
) -> Result<Vec<Statement<'o>>, Diagnostic> {
    let instance = matches!(context, ScriptContext::Instance { .. });
    rw.within.instance = instance;
    let mut steps = Steps::new(match &context {
        ScriptContext::Instance { body, .. } => *body,
        _ => None,
    });
    let mut out = Vec::with_capacity(program.directives.len() + program.body.len());
    // Upstream's parser reads a prologue as statements, which it keeps where they are.
    out.extend((program.directives.iter()).map(|d| {
        let string = rw.b.alloc(d.expression.clone_in(rw.b.allocator()));
        rw.b.moved_directive(d.span, Expression::StringLiteral(string))
    }));
    for statement in &program.body {
        // Upstream erases the types before it analyzes the component.
        // A module's types are TypeScript's emit to erase, once it is lowered.
        if is_type_only(statement) && !matches!(context, ScriptContext::File) {
            continue;
        }
        match statement {
            Statement::ExportDeclaration(export)
                if let ScriptContext::Instance { exports, .. } = &mut context =>
            {
                exports::check_declaration(rw.res, statement, &export.declaration, exports)?;
                match &export.declaration {
                    Declaration::VariableDeclaration(d) => {
                        lower_split_declaration(rw, d, &mut steps, &mut out, hoisted, names);
                    }
                    declaration
                        if let start = oxc_span::GetSpan::span(statement).start
                            && (steps.defer(start, Part::Declaration(declaration))).is_none() => {}
                    declaration => {
                        let mut declaration =
                            declaration.clone_in_with_semantic_ids(rw.b.allocator());
                        rw.visit_declaration(&mut declaration);
                        out.push(Statement::from(declaration));
                    }
                }
            }
            Statement::ExportNamedDeclaration(export)
                if let ScriptContext::Instance { exports, .. } = &mut context =>
            {
                exports::push_specifiers(rw.res, export, exports);
            }
            // TypeScript keeps an export of types only as `export {}`, which oxc's emit drops.
            Statement::ExportNamedDeclaration(export)
                if matches!(context, ScriptContext::File)
                    && !export.export_kind.is_type()
                    && !export.specifiers.is_empty()
                    && is_type_only(statement) =>
            {
                let mut kept = rw.statement(statement);
                if let Statement::ExportNamedDeclaration(export) = &mut kept {
                    export.specifiers.clear();
                }
                out.push(kept);
            }
            // The server keeps a module script's statements in their order; the client hoists its
            // imports.
            Statement::ImportDeclaration(_)
                if matches!(context, ScriptContext::File)
                    || (rw.target == Target::Server
                        && matches!(context, ScriptContext::Module)) =>
            {
                out.push(rw.statement(statement));
            }
            Statement::ImportDeclaration(_) => hoisted.push(rw.statement(statement)),
            // Upstream drops a re-export of everything, which names nothing the component can
            // export.
            Statement::ExportAllDeclaration(_) if instance => {}
            Statement::ExportFromDeclaration(export)
                if let ScriptContext::Instance { exports, .. } = &mut context =>
            {
                exports::check_reexports(export, exports)?;
            }
            // Upstream turns these into the component's exports; copying them would put an
            // `export` inside the component function.
            Statement::ExportDefaultDeclaration(_) if instance => {
                return unsupported("an export from the instance script", node_span(statement));
            }
            Statement::VariableDeclaration(d) if instance => {
                lower_split_declaration(rw, d, &mut steps, &mut out, hoisted, names);
            }
            Statement::VariableDeclaration(d) => {
                lower_declaration(rw, d, &mut out, hoisted, names);
            }
            _ if let start = oxc_span::GetSpan::span(statement).start
                && (steps.defer(start, Part::Statement(statement))).is_none() => {}
            Statement::EmptyStatement(_) => {}
            _ if rw.target == Target::Server && removed_on_server(rw.res, statement) => {
                rw.removed.push(oxc_span::GetSpan::span(statement));
            }
            _ if let Some(inspect) = inspect(rw.res, statement)
                .filter(|inspect| !(rw.dev && *inspect == Inspect::Value)) =>
            {
                if inspect == Inspect::Value {
                    let span = oxc_span::GetSpan::span(statement);
                    let empty = || Statement::new_empty_statement(span, rw.b);
                    out.extend([empty(), empty()]);
                }
            }
            _ => {
                let lowered = rw.statement(statement);
                if !declares_nothing(&lowered) {
                    out.push(lowered);
                }
            }
        }
    }
    steps.lower(rw, &mut out, hoisted, names);
    Ok(out)
}

/// Upstream `DeclarationTag`: the tag's declaration, lowered as the script's would be.
pub(in crate::lower) fn lower_declaration_tag<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    declaration: &VariableDeclaration<'_>,
    names: &Names<'_>,
) -> Vec<Statement<'o>> {
    let mut out = Vec::with_capacity(1);
    let mut hoisted = Vec::new();
    lower_declaration(rw, declaration, &mut out, &mut hoisted, names);
    out
}

/// A declaration, kept as one.
fn lower_declaration<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    declaration: &VariableDeclaration<'_>,
    out: &mut Vec<Statement<'o>>,
    hoisted: &mut Vec<Statement<'o>>,
    names: &Names<'_>,
) {
    let mut lowered = Vec::with_capacity(declaration.declarations.len());
    for d in &declaration.declarations {
        lower_declarator(rw, d, &mut lowered, hoisted, names);
    }
    out.extend(declare(rw.b, declaration, lowered));
}

/// A declaration of the instance script, whose declarators upstream gives a declaration each,
/// those in `steps` apart.
fn lower_split_declaration<'t, 'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    declaration: &'t VariableDeclaration<'t>,
    steps: &mut Steps<'_, 't>,
    out: &mut Vec<Statement<'o>>,
    hoisted: &mut Vec<Statement<'o>>,
    names: &Names<'_>,
) {
    for d in &declaration.declarations {
        if steps.defer(d.span.start, Part::Declarator(d)).is_some() {
            let mut lowered = Vec::with_capacity(1);
            lower_declarator(rw, d, &mut lowered, hoisted, names);
            out.extend(declare(rw.b, declaration, lowered));
        }
    }
}

/// `declaration` with its declarators lowered, unless none is left.
fn declare<'o>(
    b: &Builder<'o>,
    declaration: &VariableDeclaration<'_>,
    lowered: Vec<VariableDeclarator<'o>>,
) -> Option<Statement<'o>> {
    if lowered.is_empty() {
        return None;
    }
    let mut statement = b.declaration(declaration.kind, lowered);
    if let Statement::VariableDeclaration(d) = &mut statement {
        d.span = declaration.span;
        // A module's `declare` is TypeScript's emit to erase, once it is lowered.
        d.declare = declaration.declare;
    }
    Some(statement)
}

pub(super) fn lower_declarator<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    d: &VariableDeclarator<'_>,
    out: &mut Vec<VariableDeclarator<'o>>,
    hoisted: &mut Vec<Statement<'o>>,
    names: &Names<'_>,
) {
    let rune = d
        .init
        .as_ref()
        .and_then(|init| rw.res.rune(init))
        .map(|(rune, _)| rune);
    // Upstream declares `$props.id()` first in the component instead, and its client declares
    // nothing for `$inspect().with` outside development.
    if rune == Some("$props.id") || rw.target == Target::Client && inspects_with(rw.res, d) {
        return;
    }
    if !d.id.is_binding_identifier() {
        if rune.is_some_and(is_derived_rune) {
            return declarators::lower_destructured_derived(rw, d, out, names);
        }
        if rune.is_some_and(is_state_rune) {
            return declarators::lower_destructured_state(rw, d, out, names);
        }
    }
    if rune != Some("$props") {
        out.push(rw.declarator(d));
        return;
    }
    match rw.target {
        Target::Server => {
            let pattern = props::server_props_pattern(rw, &d.id);
            let mut declarator = rw.b.declarator(pattern, Some(rw.b.id("$$props")));
            declarator.span = d.span;
            out.push(declarator);
        }
        Target::Client => props::lower_client_props(rw, &d.id, out, hoisted, names),
    }
}
