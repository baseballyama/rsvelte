//! The builder's statements and declarations.

use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, BlockStatement, Expression, ImportDeclarationSpecifier,
    ImportOrExportKind, ModuleExportName, Statement, StringLiteral, VariableDeclarationKind,
    VariableDeclarator,
};
use oxc_span::{SPAN, Span};

use super::Builder;

impl<'o> Builder<'o> {
    /// `expression;`. A string is put in parentheses, as esrap prints a statement that is not a
    /// directive, so that it does not read as one.
    #[must_use]
    pub fn statement(&self, expression: Expression<'o>) -> Statement<'o> {
        let expression = match expression {
            Expression::StringLiteral(_) => {
                Expression::new_parenthesized_expression(SPAN, expression, self)
            }
            expression => expression,
        };
        Statement::new_expression_statement(SPAN, expression, self)
    }

    /// A directive moved out of its prologue, which esrap prints bare wherever it stands; `span` is
    /// the directive's, or empty for one the lowering adds.
    #[must_use]
    pub fn moved_directive(&self, span: Span, string: Expression<'o>) -> Statement<'o> {
        debug_assert!(
            matches!(string, Expression::StringLiteral(_)),
            "a directive is a string"
        );
        let statement = Statement::new_expression_statement(span, string, self);
        if let Statement::ExpressionStatement(moved) = &statement {
            self.directives
                .borrow_mut()
                .push(crate::print::address(moved));
        }
        statement
    }

    pub fn block(&self, body: impl IntoIterator<Item = Statement<'o>>) -> Statement<'o> {
        Statement::new_block_statement(SPAN, self.vec(body), self)
    }

    #[must_use]
    pub fn return_(&self, argument: Option<Expression<'o>>) -> Statement<'o> {
        Statement::new_return_statement(SPAN, argument, self)
    }

    /// `export default value`.
    #[must_use]
    pub fn export_default(&self, value: Expression<'o>) -> Statement<'o> {
        Statement::new_export_default_declaration(SPAN, value.into(), self)
    }

    /// `import { imported as local, … } from "source"`.
    pub fn import<'n>(
        &self,
        specifiers: impl IntoIterator<Item = (&'n str, &'n str)>,
        source: &str,
    ) -> Statement<'o> {
        let specifiers = specifiers.into_iter().map(|(imported, local)| {
            ImportDeclarationSpecifier::new_import_specifier(
                SPAN,
                ModuleExportName::new_identifier_name(SPAN, self.str(imported), self),
                BindingIdentifier::new(SPAN, self.str(local), self),
                ImportOrExportKind::Value,
                self,
            )
        });
        Statement::new_import_declaration(
            SPAN,
            Some(self.vec(specifiers)),
            StringLiteral::new(SPAN, self.str(source), None, self),
            None,
            None,
            ImportOrExportKind::Value,
            self,
        )
    }

    /// `import local from "source"`.
    #[must_use]
    pub fn import_default(&self, local: &str, source: &str) -> Statement<'o> {
        let local = BindingIdentifier::new(SPAN, self.str(local), self);
        Statement::new_import_declaration(
            SPAN,
            Some(
                self.vec([ImportDeclarationSpecifier::new_import_default_specifier(
                    SPAN, local, self,
                )]),
            ),
            StringLiteral::new(SPAN, self.str(source), None, self),
            None,
            None,
            ImportOrExportKind::Value,
            self,
        )
    }

    /// `try { body } finally { finalizer }`
    pub fn try_finally(
        &self,
        body: impl IntoIterator<Item = Statement<'o>>,
        finalizer: impl IntoIterator<Item = Statement<'o>>,
    ) -> Statement<'o> {
        let body = BlockStatement::boxed(SPAN, self.vec(body), self);
        let finalizer = BlockStatement::boxed(SPAN, self.vec(finalizer), self);
        Statement::new_try_statement(SPAN, body, None, Some(finalizer), self)
    }

    #[must_use]
    pub fn if_(
        &self,
        test: Expression<'o>,
        consequent: Statement<'o>,
        alternate: Option<Statement<'o>>,
    ) -> Statement<'o> {
        Statement::new_if_statement(SPAN, test, consequent, alternate, self)
    }

    #[must_use]
    pub fn declarator(
        &self,
        pattern: BindingPattern<'o>,
        init: Option<Expression<'o>>,
    ) -> VariableDeclarator<'o> {
        VariableDeclarator::new(SPAN, pattern, None, init, false, self)
    }

    pub fn declaration(
        &self,
        kind: VariableDeclarationKind,
        declarators: impl IntoIterator<Item = VariableDeclarator<'o>>,
    ) -> Statement<'o> {
        Statement::new_variable_declaration(SPAN, kind, self.vec(declarators), false, self)
    }

    /// `kind name = init;`
    #[must_use]
    pub fn declare(
        &self,
        kind: VariableDeclarationKind,
        name: &str,
        init: Option<Expression<'o>>,
    ) -> Statement<'o> {
        self.declaration(kind, [self.declarator(self.binding(name), init)])
    }

    #[must_use]
    pub fn var(&self, name: &str, init: Expression<'o>) -> Statement<'o> {
        self.declare(VariableDeclarationKind::Var, name, Some(init))
    }

    #[must_use]
    pub fn let_(&self, name: &str, init: Option<Expression<'o>>) -> Statement<'o> {
        self.declare(VariableDeclarationKind::Let, name, init)
    }

    /// `let name = init;`, the name declared at `span`, which the source map points back to.
    #[must_use]
    pub fn let_at(&self, name: &str, span: Span, init: Option<Expression<'o>>) -> Statement<'o> {
        let declarator = self.declarator(self.binding_at(name, span), init);
        self.declaration(VariableDeclarationKind::Let, [declarator])
    }

    /// `const name = init;`, the name declared at `span`, which the source map points back to.
    #[must_use]
    pub fn const_at(&self, name: &str, span: Span, init: Expression<'o>) -> Statement<'o> {
        let declarator = self.declarator(self.binding_at(name, span), Some(init));
        self.declaration(VariableDeclarationKind::Const, [declarator])
    }

    #[must_use]
    pub fn const_(&self, name: &str, init: Expression<'o>) -> Statement<'o> {
        self.declare(VariableDeclarationKind::Const, name, Some(init))
    }
}
