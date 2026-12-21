//! `compilerOptions.warningFilter` read without running it: a function that returns a test of the
//! warning's `code` and `message` against string literals. Any other function is unknown here, so
//! it filters nothing.

use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrayExpressionElement, ArrowFunctionBody, BinaryOperator, BindingPattern, Expression,
    LogicalOperator, PropertyKey, Statement, UnaryOperator,
};
use oxc_semantic::SymbolFlags;

use super::{Evaluator, Warning};

#[cfg(test)]
mod tests;

/// What the filter returns for a warning: `true` keeps it.
#[derive(Debug)]
pub(super) enum Predicate {
    Constant(bool),
    Not(Box<Self>),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    /// `a === b`, or `a !== b` where `negated`.
    Equals(Text, Text, bool),
    StartsWith(Text, String),
    EndsWith(Text, String),
    Contains(Text, String),
    /// `[...].includes(text)`.
    OneOf(Vec<String>, Text),
}

/// A string the filter reads.
#[derive(Clone, Debug)]
pub(super) enum Text {
    Code,
    Message,
    Literal(String),
}

impl Text {
    fn of<'w>(&'w self, warning: &'w Warning) -> &'w str {
        match self {
            Self::Code => &warning.code,
            Self::Message => &warning.message,
            Self::Literal(text) => text,
        }
    }
}

impl Predicate {
    pub(super) fn holds(&self, warning: &Warning) -> bool {
        match self {
            Self::Constant(value) => *value,
            Self::Not(inner) => !inner.holds(warning),
            Self::And(left, right) => left.holds(warning) && right.holds(warning),
            Self::Or(left, right) => left.holds(warning) || right.holds(warning),
            Self::Equals(left, right, negated) => {
                (left.of(warning) == right.of(warning)) != *negated
            }
            Self::StartsWith(text, prefix) => text.of(warning).starts_with(prefix.as_str()),
            Self::EndsWith(text, suffix) => text.of(warning).ends_with(suffix.as_str()),
            Self::Contains(text, part) => text.of(warning).contains(part.as_str()),
            Self::OneOf(items, text) => items.iter().any(|item| item == text.of(warning)),
        }
    }
}

/// How the function names the warning: as a whole, or by the fields it destructures.
enum Parameter<'a> {
    Whole(&'a str),
    Fields(Vec<(&'a str, Text)>),
}

impl<'a> Evaluator<'a> {
    /// The test `function` makes, or `None` when it is no function this reads.
    pub(super) fn warning_filter(&self, function: &'a Expression<'a>) -> Option<Predicate> {
        let (parameter, body) = match function {
            Expression::ArrowFunctionExpression(arrow) => {
                let parameter = arrow.params.items.first()?;
                let body = match &arrow.body {
                    ArrowFunctionBody::FunctionBody(body) => match body.statements.as_slice() {
                        [Statement::ReturnStatement(statement)] => statement.argument.as_ref()?,
                        _ => return None,
                    },
                    body => body.as_expression()?,
                };
                (&parameter.pattern, body)
            }
            Expression::FunctionExpression(function) => {
                let parameter = function.params.items.first()?;
                let statements = &function.body.as_ref()?.statements;
                let [Statement::ReturnStatement(statement)] = statements.as_slice() else {
                    return None;
                };
                (&parameter.pattern, statement.argument.as_ref()?)
            }
            Expression::Identifier(_) => return self.warning_filter(self.constant(function)?),
            _ => return None,
        };
        let parameter = match parameter {
            BindingPattern::BindingIdentifier(name) => Parameter::Whole(name.name.as_str()),
            BindingPattern::ObjectPattern(pattern) if pattern.rest.is_none() => Parameter::Fields(
                (pattern.properties.iter())
                    .map(|property| {
                        let PropertyKey::StaticIdentifier(key) = &property.key else {
                            return None;
                        };
                        let BindingPattern::BindingIdentifier(local) = &property.value else {
                            return None;
                        };
                        Some((local.name.as_str(), field(key.name.as_str())?))
                    })
                    .collect::<Option<_>>()?,
            ),
            _ => return None,
        };
        self.predicate(body, &parameter)
    }

    fn predicate(&self, node: &'a Expression<'a>, parameter: &Parameter<'a>) -> Option<Predicate> {
        Some(match node {
            Expression::ParenthesizedExpression(inner) => {
                return self.predicate(&inner.expression, parameter);
            }
            Expression::BooleanLiteral(literal) => Predicate::Constant(literal.value),
            Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::LogicalNot => {
                Predicate::Not(Box::new(self.predicate(&unary.argument, parameter)?))
            }
            Expression::LogicalExpression(logical) => {
                let left = Box::new(self.predicate(&logical.left, parameter)?);
                let right = Box::new(self.predicate(&logical.right, parameter)?);
                match logical.operator {
                    LogicalOperator::And => Predicate::And(left, right),
                    LogicalOperator::Or => Predicate::Or(left, right),
                    LogicalOperator::Coalesce => return None,
                }
            }
            Expression::BinaryExpression(binary) => {
                let negated = match binary.operator {
                    BinaryOperator::StrictEquality | BinaryOperator::Equality => false,
                    BinaryOperator::StrictInequality | BinaryOperator::Inequality => true,
                    _ => return None,
                };
                let left = string_of(&binary.left, parameter)?;
                Predicate::Equals(left, string_of(&binary.right, parameter)?, negated)
            }
            Expression::CallExpression(call) => {
                let Expression::StaticMemberExpression(callee) = &call.callee else {
                    return None;
                };
                let [argument] = call.arguments.as_slice() else {
                    return None;
                };
                let argument = argument.as_expression()?;
                let method = callee.property.name.as_str();
                if method == "includes"
                    && let Some(items) = self.strings(&callee.object)
                {
                    return Some(Predicate::OneOf(items, string_of(argument, parameter)?));
                }
                let text = string_of(&callee.object, parameter)?;
                let Text::Literal(literal) = string_of(argument, parameter)? else {
                    return None;
                };
                match method {
                    "startsWith" => Predicate::StartsWith(text, literal),
                    "endsWith" => Predicate::EndsWith(text, literal),
                    "includes" => Predicate::Contains(text, literal),
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// The string literals of an array, written there or in a `const` it names.
    fn strings(&self, node: &'a Expression<'a>) -> Option<Vec<String>> {
        match node {
            Expression::ArrayExpression(array) => (array.elements.iter())
                .map(|element| match element {
                    ArrayExpressionElement::StringLiteral(literal) => {
                        Some(literal.value.display().to_string())
                    }
                    _ => None,
                })
                .collect(),
            Expression::Identifier(_) => self.strings(self.constant(node)?),
            _ => None,
        }
    }

    /// What a `const` that `node` names is initialized with, where it declares the name alone.
    fn constant(&self, node: &'a Expression<'a>) -> Option<&'a Expression<'a>> {
        let Expression::Identifier(identifier) = node else {
            return None;
        };
        let scoping = self.semantic.scoping();
        let symbol = scoping
            .get_reference(identifier.reference_id.get()?)
            .symbol_id()?;
        if !scoping
            .symbol_flags(symbol)
            .contains(SymbolFlags::ConstVariable)
        {
            return None;
        }
        let AstKind::VariableDeclarator(declarator) = self
            .semantic
            .nodes()
            .kind(scoping.symbol_declaration(symbol))
        else {
            return None;
        };
        matches!(declarator.id, BindingPattern::BindingIdentifier(_))
            .then_some(declarator.init.as_ref())
            .flatten()
    }
}

/// The string `node` is: a literal or a field of the warning.
fn string_of<'a>(node: &'a Expression<'a>, parameter: &Parameter<'a>) -> Option<Text> {
    match (node, parameter) {
        (Expression::StringLiteral(literal), _) => {
            Some(Text::Literal(literal.value.display().to_string()))
        }
        (Expression::TemplateLiteral(template), _) if template.expressions.is_empty() => {
            let quasi = template.quasis.first()?;
            Some(Text::Literal(
                quasi.value.cooked.as_ref()?.display().to_string(),
            ))
        }
        (Expression::StaticMemberExpression(member), Parameter::Whole(name)) => {
            let Expression::Identifier(object) = &member.object else {
                return None;
            };
            (object.name == *name)
                .then(|| field(member.property.name.as_str()))
                .flatten()
        }
        (Expression::Identifier(identifier), Parameter::Fields(fields)) => (fields.iter())
            .find(|(local, _)| identifier.name == *local)
            .map(|(_, text)| text.clone()),
        _ => None,
    }
}

/// The warning's field `name`, of those the filter can test.
fn field(name: &str) -> Option<Text> {
    match name {
        "code" => Some(Text::Code),
        "message" => Some(Text::Message),
        _ => None,
    }
}
