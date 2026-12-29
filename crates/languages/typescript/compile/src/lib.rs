//! TypeScript compilation: erase the types of an oxc tree and print it as JavaScript.

use oxc_allocator::Allocator;
use oxc_ast::ast::Program;
use oxc_ast_visit::VisitMut;
use oxc_parser::{ParseOptions, Parser};

use crate::original_text::OriginalText;
use crate::strip::Strip;

mod task;
pub use task::register;

pub mod build;
mod comment_owners;
mod erased_comments;
pub mod features;
pub mod instantiation;
pub mod lower;
pub mod original_text;
pub mod parentheses;
pub mod print;
pub mod prologue;
pub mod strip;

/// TypeScript's emit of a `.ts` file [`features::first_erasure_feature`] found nothing to refuse
/// in.
#[must_use]
pub fn emit(program: &Program<'_>) -> String {
    let allocator = Allocator::default();
    // The tree keeps no parentheses, and the emit keeps those of the source.
    let options = ParseOptions {
        preserve_parens: true,
        parse_regular_expression: true,
        whitespace_beyond_ecmascript: true,
        ..ParseOptions::default()
    };
    let parsed = Parser::new(&allocator, program.source_text, program.source_type)
        .with_options(options)
        .parse();
    // The tree read the same text, and let pass only what tsc's checker reports.
    debug_assert!(!parsed.fatal_error, "the tree read the same text");
    let mut program = parsed.program;
    // The printer writes every comment it meets, and TypeScript's function for an enum or a
    // namespace has no place for some.
    let lowered = erased_comments::LoweredComments::new(&program);
    program
        .comments
        .retain(|comment| !lowered.leaves_out(comment));
    let owners = comment_owners::CommentOwners::new(&program);
    // Before the types go: an `import type` still makes the file a module.
    let module = prologue::is_external_module(&program);
    prologue::ensure_use_strict(&allocator, &mut program);
    parentheses::AroundAssertions::new(&allocator).visit_program(&mut program);
    OriginalText::new(&allocator).visit_program(&mut program);
    // Before the lowering, which turns the TypeScript that decides it into JavaScript.
    strip::constructor::StaticConstructors::new(&allocator).visit_program(&mut program);
    // The erasure below reads no scoping, so the lowering's goes unused.
    drop(lower::lower(&allocator, &mut program));
    Strip::verbatim(&allocator).visit_program(&mut program);
    prologue::keep_module(&allocator, &mut program, module);
    parentheses::Factory::new(&allocator).visit_program(&mut program);
    owners.hand_over(&program);
    print::print_with_parentheses(&program)
}

/// Takes no options.
pub static EXTENSION: rsvelte_plugin_interface::Extension = rsvelte_plugin_interface::Extension {
    identifier: "typescript.compile",
    install: |registry, _| {
        register(registry);
        Ok(())
    },
};
