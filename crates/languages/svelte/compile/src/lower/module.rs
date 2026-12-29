//! A `.svelte.js` module (upstream `compileModule`): its script lowered as a component's module
//! script is, with no component around it.

use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{ImportOrExportKind, Program, Statement};
use oxc_semantic::SemanticBuilder;
use oxc_span::{SPAN, SourceType};
use oxc_transformer::{TransformOptions, Transformer};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_semantic::resolve::Resolution;
use rsvelte_typescript_tree::document_span;

use super::validation::check_runes;
use super::{Builder, Erasure, Unit, builder, prepare, script, validate_unit};
use crate::input::{CompileInput, Target};
use crate::rejection::Rejection;

/// The module of one target, in `allocator`; its spans index the module's text.
///
/// # Errors
///
/// What upstream rejects, or what this port does not lower yet.
pub(crate) fn lower_module<'o>(
    input: &CompileInput<'_>,
    res: &Resolution,
    target: Target,
    dev: bool,
    allocator: &'o Allocator,
) -> Result<super::Output<'o>, Rejection> {
    let validated = validate_unit(input, res, Unit::Module, Erasure::Svelte, false)?;
    check_runes(input, res, Unit::Module, (target, dev), false)?;
    let component = &input.component;
    let program = component
        .javascript
        .get_program(component.module.expect("a module is one program"));
    let b = Builder::new(allocator);
    let names = prepare::names(res);
    // Upstream's `is_ignored` holds in a development build only.
    let ignores = if dev {
        rsvelte_svelte_semantic::warnings::Ignores::of_module(
            component.javascript,
            component.module.expect("a module is one program"),
            component.source_text,
        )
    } else {
        rsvelte_svelte_semantic::warnings::Ignores::default()
    };
    let tracker = super::dev::Tracker::new(component.source_text, component.filename, &ignores);
    let mut rewrite = script::ScriptRewrite {
        stores: &validated.stores,
        names: Some(&names),
        experimental_async: input.experimental_async,
        dev,
        tracker: Some(&tracker),
        ..script::ScriptRewrite::new(&b, target, res, Unit::Module)
    };
    let mut hoisted = Vec::new();
    let statements = script::lower_script(
        &mut rewrite,
        program,
        &mut hoisted,
        &names,
        script::ScriptContext::File,
    )?;
    let runtime = target.runtime();
    let mut out = Program::new(
        SPAN,
        SourceType::mjs(),
        b.str(component.source_text),
        b.vec(
            program
                .comments
                .iter()
                .filter(|comment| script::outside(&rewrite.removed, comment.span))
                .cloned(),
        ),
        None,
        [],
        b.vec(hoisted.into_iter().chain(statements)),
        &b,
    );
    if program.source_type.is_typescript() {
        typescript_emit(&b, allocator, program, component.filename, &mut out)?;
    }
    out.body.insert(0, builder::import(&b, Some("$"), runtime));
    if tracker.tracing.get() && target == Target::Client {
        out.body.insert(
            1,
            builder::import(&b, None, "svelte/internal/flags/tracing"),
        );
    }
    Ok(super::Output {
        program: out,
        directives: b.directives(),
    })
}

/// TypeScript's emit of a `.svelte.ts` module, which upstream reads instead of the module: enums
/// and namespaces lowered as `ts.compile` lowers them, then oxc's transform erases the types as
/// `verbatimModuleSyntax` does and lowers parameter properties, and a script is strict.
fn typescript_emit<'o>(
    b: &Builder<'o>,
    allocator: &'o Allocator,
    source: &Program<'_>,
    filename: &str,
    out: &mut Program<'o>,
) -> Result<(), Diagnostic> {
    out.source_type = SourceType::ts();
    // One analysis: the lowering's own when it lowers an enum or a namespace. It covers only what
    // removing type-only imports reads; its emitted names have no symbols or references.
    let scoping = rsvelte_typescript_compile::lower::lower(allocator, out).unwrap_or_else(|| {
        (SemanticBuilder::new()
            .with_build_jsdoc(false)
            .with_enum_eval(true))
        .build(out)
        .semantic
        .into_scoping()
    });
    let mut options = TransformOptions::default();
    options.typescript.only_remove_type_imports = true;
    let transformed =
        Transformer::new(allocator, Path::new(filename), &options).build_with_scoping(scoping, out);
    out.source_type = SourceType::mjs();
    if let Some(error) = transformed.diagnostics.first() {
        // oxc's transform labels the node it cannot emit, in the module's own text.
        let span = error.labels.first().map_or_else(
            || document_span(source.span),
            |label| Span::new(label.offset(), label.offset() + label.len()),
        );
        return Err(Diagnostic::error(
            "typescript_transform",
            error.message.to_string(),
            span,
        ));
    }
    // TypeScript keeps a script strict, and a module that its emit leaves without an import or an
    // export a module.
    let module = source.body.iter().any(Statement::is_module_declaration);
    if !module {
        // TypeScript reads a directive by its value, escapes and all.
        if !(source.directives.iter()).any(|d| d.expression.value == "use strict") {
            out.body
                .insert(0, b.moved_directive(SPAN, b.string("use strict")));
        }
    } else if !out.body.iter().any(Statement::is_module_declaration) {
        let nothing =
            Statement::new_export_named_declaration(SPAN, b.vec([]), ImportOrExportKind::Value, b);
        out.body.push(nothing);
    }
    Ok(())
}
