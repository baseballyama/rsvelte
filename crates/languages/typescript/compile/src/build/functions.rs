//! The builder's patterns, parameters and functions.

use oxc_allocator::ArenaBox;
use oxc_ast::ast;
use oxc_ast::ast::{
    ArrowFunctionBody, BindingPattern, Expression, FormalParameter, FormalParameterKind,
    FormalParameters, Function, FunctionBody, FunctionType, Statement,
};
use oxc_span::{SPAN, Span};

use super::Builder;

impl<'o> Builder<'o> {
    #[must_use]
    pub fn binding(&self, name: &str) -> BindingPattern<'o> {
        BindingPattern::new_binding_identifier(SPAN, self.str(name), self)
    }

    /// A binding of `name` at `span`, which the source map points back to.
    #[must_use]
    pub fn binding_at(&self, name: &str, span: Span) -> BindingPattern<'o> {
        BindingPattern::new_binding_identifier(span, self.str(name), self)
    }

    #[must_use]
    pub fn parameter(&self, pattern: BindingPattern<'o>) -> FormalParameter<'o> {
        FormalParameter::new(
            SPAN,
            [],
            pattern,
            None,
            None,
            false,
            None,
            false,
            false,
            self,
        )
    }

    pub fn parameters<'n>(
        &self,
        names: impl IntoIterator<Item = &'n str>,
    ) -> ArenaBox<'o, FormalParameters<'o>> {
        self.formal_parameters(names.into_iter().map(|n| self.parameter(self.binding(n))))
    }

    pub fn formal_parameters(
        &self,
        items: impl IntoIterator<Item = FormalParameter<'o>>,
    ) -> ArenaBox<'o, FormalParameters<'o>> {
        FormalParameters::boxed(
            SPAN,
            FormalParameterKind::ArrowFormalParameters,
            self.vec(items),
            None,
            self,
        )
    }

    #[must_use]
    pub fn arrow(
        &self,
        parameters: ArenaBox<'o, FormalParameters<'o>>,
        body: Expression<'o>,
    ) -> Expression<'o> {
        Expression::new_arrow_function_expression(
            SPAN,
            false,
            None,
            parameters,
            None,
            ArrowFunctionBody::from(body),
            self,
        )
    }

    pub fn arrow_block(
        &self,
        parameters: ArenaBox<'o, FormalParameters<'o>>,
        body: impl IntoIterator<Item = Statement<'o>>,
        is_async: bool,
    ) -> Expression<'o> {
        self.arrow_block_at(SPAN, parameters, body, is_async)
    }

    /// [`Builder::arrow_block`] whose body stands at `body_span` in the source.
    pub fn arrow_block_at(
        &self,
        body_span: Span,
        parameters: ArenaBox<'o, FormalParameters<'o>>,
        body: impl IntoIterator<Item = Statement<'o>>,
        is_async: bool,
    ) -> Expression<'o> {
        Expression::new_arrow_function_expression(
            SPAN,
            is_async,
            None,
            parameters,
            None,
            ArrowFunctionBody::FunctionBody(self.function_body_at(body_span, body)),
            self,
        )
    }

    pub fn function_body(
        &self,
        body: impl IntoIterator<Item = Statement<'o>>,
    ) -> ArenaBox<'o, FunctionBody<'o>> {
        self.function_body_at(SPAN, body)
    }

    fn function_body_at(
        &self,
        span: Span,
        body: impl IntoIterator<Item = Statement<'o>>,
    ) -> ArenaBox<'o, FunctionBody<'o>> {
        FunctionBody::boxed(span, [], self.vec(body), self)
    }

    pub fn function_expression(
        &self,
        name: Option<&str>,
        parameters: ArenaBox<'o, FormalParameters<'o>>,
        body: impl IntoIterator<Item = Statement<'o>>,
        is_async: bool,
    ) -> Expression<'o> {
        Expression::FunctionExpression(self.function(name, parameters, body, is_async))
    }

    /// A function expression's function, which a method holds without the expression.
    pub fn function(
        &self,
        name: Option<&str>,
        parameters: ArenaBox<'o, FormalParameters<'o>>,
        body: impl IntoIterator<Item = Statement<'o>>,
        is_async: bool,
    ) -> ArenaBox<'o, Function<'o>> {
        Function::boxed(
            SPAN,
            FunctionType::FunctionExpression,
            name.map(|n| ast::BindingIdentifier::new(SPAN, self.str(n), self)),
            false,
            is_async,
            false,
            None,
            None,
            parameters,
            None,
            Some(self.function_body(body)),
            self,
        )
    }

    pub fn function_declaration(
        &self,
        name: &str,
        parameters: ArenaBox<'o, FormalParameters<'o>>,
        body: impl IntoIterator<Item = Statement<'o>>,
        is_async: bool,
    ) -> Statement<'o> {
        self.function_declaration_at(SPAN, name, parameters, body, is_async)
    }

    /// [`Builder::function_declaration`] whose body stands at `body_span` in the source.
    pub fn function_declaration_at(
        &self,
        body_span: Span,
        name: &str,
        parameters: ArenaBox<'o, FormalParameters<'o>>,
        body: impl IntoIterator<Item = Statement<'o>>,
        is_async: bool,
    ) -> Statement<'o> {
        Statement::new_function_declaration(
            SPAN,
            FunctionType::FunctionDeclaration,
            Some(ast::BindingIdentifier::new(SPAN, self.str(name), self)),
            false,
            is_async,
            false,
            None,
            None,
            parameters,
            None,
            Some(self.function_body_at(body_span, body)),
            self,
        )
    }

    /// The parameter `name = value`.
    #[must_use]
    pub fn default_parameter(&self, name: &str, value: Expression<'o>) -> FormalParameter<'o> {
        self.default_parameter_at(name, SPAN, value)
    }

    /// [`Builder::default_parameter`], the name declared at `span`.
    #[must_use]
    pub fn default_parameter_at(
        &self,
        name: &str,
        span: Span,
        value: Expression<'o>,
    ) -> FormalParameter<'o> {
        let mut parameter = self.parameter(self.binding_at(name, span));
        parameter.initializer = Some(self.alloc(value));
        parameter
    }

    /// `...name`
    #[must_use]
    pub fn rest_parameter(&self, name: &str) -> ArenaBox<'o, ast::FormalParameterRest<'o>> {
        let element = ast::BindingRestElement::new(SPAN, self.binding(name), self);
        ast::FormalParameterRest::boxed(SPAN, [], element, None, self)
    }

    /// `function (...rest) { body }`.
    pub fn rest_function(
        &self,
        rest: &str,
        body: impl IntoIterator<Item = Statement<'o>>,
    ) -> Expression<'o> {
        let parameters = FormalParameters::boxed(
            SPAN,
            FormalParameterKind::FormalParameter,
            self.vec([]),
            Some(self.rest_parameter(rest)),
            self,
        );
        self.function_expression(None, parameters, body, false)
    }
}
