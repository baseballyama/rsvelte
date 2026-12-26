//! The prologues of TypeScript's emit, which upstream reads instead of the module: a string
//! statement that opens a statement list once the emit erased what stood before it is a directive
//! there.

use oxc_ast::ast::{Expression, FunctionBody, Program, Statement};
use oxc_ast_visit::{Visit, walk};

use super::Builder;

/// Marks each string statement that opens `program`'s body or a function's as a directive.
pub(super) fn mark<'o>(b: &Builder<'o>, program: &Program<'o>) {
    Prologues { b }.visit_program(program);
}

struct Prologues<'b, 'o> {
    b: &'b Builder<'o>,
}

impl<'o> Prologues<'_, 'o> {
    fn mark(&self, statements: &[Statement<'o>]) {
        for statement in statements {
            let Statement::ExpressionStatement(statement) = statement else {
                return;
            };
            // A string in parentheses is none, and its statement starts at the parenthesis.
            match &statement.expression {
                Expression::StringLiteral(string) if string.span.start == statement.span.start => {
                    self.b.mark_directive(statement);
                }
                _ => return,
            }
        }
    }
}

impl<'o> Visit<'o> for Prologues<'_, 'o> {
    fn visit_program(&mut self, it: &Program<'o>) {
        self.mark(&it.body);
        walk::walk_program(self, it);
    }

    fn visit_function_body(&mut self, it: &FunctionBody<'o>) {
        self.mark(&it.statements);
        walk::walk_function_body(self, it);
    }
}
