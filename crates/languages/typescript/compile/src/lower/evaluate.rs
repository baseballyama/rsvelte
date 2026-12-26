//! The values of enum members, as TypeScript's checker evaluates them (`createEvaluator`): an
//! initializer of literals and operators that reads the members of enums and what a `const` with
//! no type annotation holds.

use oxc_ast::AstKind;
use oxc_ast::ast::{BinaryOperator, Expression, TSEnumDeclaration, UnaryOperator};
use oxc_semantic::{AstNodes, NodeId, Scoping, Semantic};
use oxc_span::{GetSpan, Span};
use oxc_syntax::number::ToJsString;
use oxc_syntax::scope::ScopeId;
use oxc_syntax::symbol::{SymbolFlags, SymbolId};
use rustc_hash::{FxHashMap, FxHashSet};

/// A constant value.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Constant {
    Number(f64),
    String(String),
}

/// An evaluation: its value, if constant, and TypeScript's `isSyntacticallyString`, which keeps a
/// string member from a reverse mapping.
#[derive(Clone, Debug, Default)]
pub(super) struct Evaluated {
    pub(super) value: Option<Constant>,
    pub(super) syntactically_string: bool,
}

impl Evaluated {
    const fn number(n: f64) -> Self {
        Self {
            value: Some(Constant::Number(n)),
            syntactically_string: false,
        }
    }

    /// Whether TypeScript writes the member without a reverse mapping.
    pub(super) const fn is_string(&self) -> bool {
        self.syntactically_string || matches!(self.value, Some(Constant::String(_)))
    }
}

/// The value of every enum member of the file, by the member's symbol.
pub(super) fn member_values(semantic: &Semantic<'_>) -> FxHashMap<SymbolId, Evaluated> {
    let mut evaluator = Evaluator {
        nodes: semantic.nodes(),
        scoping: semantic.scoping(),
        values: FxHashMap::default(),
        started: FxHashSet::default(),
    };
    for node in semantic.nodes().iter() {
        if let AstKind::TSEnumDeclaration(declaration) = node.kind() {
            evaluator.enum_values(declaration);
        }
    }
    evaluator.values
}

struct Evaluator<'s, 'a> {
    nodes: &'s AstNodes<'a>,
    scoping: &'s Scoping,
    values: FxHashMap<SymbolId, Evaluated>,
    /// The enum bodies whose members are evaluated or being evaluated.
    started: FxHashSet<ScopeId>,
}

/// Where an expression is evaluated: the member or declarator it initializes, and its scope.
#[derive(Clone, Copy)]
struct Location {
    span: Span,
    scope: ScopeId,
    node: NodeId,
}

impl<'a> Evaluator<'_, 'a> {
    /// `computeEnumMemberValues`: a member without an initializer follows a number by one.
    fn enum_values(&mut self, declaration: &TSEnumDeclaration<'a>) {
        let scope = declaration.body.scope_id();
        if declaration.declare || !self.started.insert(scope) {
            return;
        }
        let mut auto = Some(0.0);
        for member in &declaration.body.members {
            let evaluated = member.initializer.as_ref().map_or_else(
                || Evaluated {
                    value: auto.map(Constant::Number),
                    syntactically_string: false,
                },
                |initializer| {
                    let location = Location {
                        span: member.span,
                        scope,
                        node: member.node_id.get(),
                    };
                    self.evaluate(initializer, location)
                },
            );
            auto = match evaluated.value {
                Some(Constant::Number(n)) => Some(n + 1.0),
                _ => None,
            };
            let name = member.id.static_name();
            let symbol =
                (name.as_str()).and_then(|name| self.scoping.get_binding(scope, name.into()));
            if let Some(symbol) = symbol {
                self.values.insert(symbol, evaluated);
            }
        }
    }

    /// `evaluate`, of `expression` at `location`, which what it reads must be declared before.
    fn evaluate(&mut self, expression: &Expression<'a>, location: Location) -> Evaluated {
        let mut syntactically_string = false;
        let value = match expression.without_parentheses() {
            Expression::NumericLiteral(n) => Some(Constant::Number(n.value)),
            // A string with a lone surrogate is left unevaluated.
            Expression::StringLiteral(s) => {
                return Evaluated {
                    value: s.value.as_str().map(|s| Constant::String(s.to_owned())),
                    syntactically_string: true,
                };
            }
            Expression::TemplateLiteral(template) => {
                let mut text = String::new();
                for (index, quasi) in template.quasis.iter().enumerate() {
                    let Some(cooked) = quasi.value.cooked.and_then(oxc_str::JSStr::as_str) else {
                        return Evaluated {
                            value: None,
                            syntactically_string: true,
                        };
                    };
                    text.push_str(cooked);
                    if let Some(expression) = template.expressions.get(index) {
                        match self.evaluate(expression, location).value {
                            Some(Constant::String(s)) => text.push_str(&s),
                            Some(Constant::Number(n)) => text.push_str(&n.to_js_string()),
                            None => {
                                return Evaluated {
                                    value: None,
                                    syntactically_string: true,
                                };
                            }
                        }
                    }
                }
                return Evaluated {
                    value: Some(Constant::String(text)),
                    syntactically_string: true,
                };
            }
            Expression::UnaryExpression(unary) => {
                match self.evaluate(&unary.argument, location).value {
                    Some(Constant::Number(n)) => match unary.operator {
                        UnaryOperator::UnaryPlus => Some(Constant::Number(n)),
                        UnaryOperator::UnaryNegation => Some(Constant::Number(-n)),
                        UnaryOperator::BitwiseNot => {
                            Some(Constant::Number(f64::from(!to_int32(n))))
                        }
                        _ => None,
                    },
                    _ => None,
                }
            }
            Expression::BinaryExpression(binary) => {
                let left = self.evaluate(&binary.left, location);
                let right = self.evaluate(&binary.right, location);
                let addition = binary.operator == BinaryOperator::Addition;
                syntactically_string =
                    (left.syntactically_string || right.syntactically_string) && addition;
                match (left.value, right.value) {
                    (Some(Constant::Number(l)), Some(Constant::Number(r))) => {
                        arithmetic(binary.operator, l, r).map(Constant::Number)
                    }
                    (Some(l), Some(r)) if addition => {
                        let mut joined = text(l);
                        joined.push_str(&text(r));
                        Some(Constant::String(joined))
                    }
                    _ => None,
                }
            }
            expression @ (Expression::Identifier(_)
            | Expression::StaticMemberExpression(_)
            | Expression::ComputedMemberExpression(_)) => {
                return self.entity(expression, location);
            }
            _ => None,
        };
        Evaluated {
            value,
            syntactically_string,
        }
    }

    /// `evaluateEntityNameExpression` and `evaluateElementAccessExpression`: a member of an enum,
    /// a constant, `NaN` or `Infinity`.
    fn entity(&mut self, expression: &Expression<'a>, location: Location) -> Evaluated {
        if let Expression::Identifier(id) = expression
            && (id.name == "NaN" || id.name == "Infinity")
            && self.resolve(expression, location.scope).is_none()
        {
            return Evaluated::number(if id.name == "NaN" {
                f64::NAN
            } else {
                f64::INFINITY
            });
        }
        let Some(symbol) = self.resolve(expression, location.scope) else {
            return Evaluated::default();
        };
        let flags = self.scoping.symbol_flags(symbol);
        let declaration = self.scoping.symbol_declaration(symbol);
        if flags.contains(SymbolFlags::EnumMember) {
            let member = self.nodes.kind(declaration).span();
            // A member reads itself as nothing, and one declared after it as zero.
            if member == location.span {
                return Evaluated::default();
            }
            if member.end > location.span.start {
                return Evaluated::number(0.0);
            }
            if !self.values.contains_key(&symbol)
                && let Some(AstKind::TSEnumDeclaration(enum_declaration)) = (self.nodes)
                    .ancestor_kinds(declaration)
                    .find(|kind| matches!(kind, AstKind::TSEnumDeclaration(_)))
            {
                self.enum_values(enum_declaration);
            }
            return self.values.get(&symbol).cloned().unwrap_or_default();
        }
        if flags.contains(SymbolFlags::ConstVariable)
            && let AstKind::VariableDeclarator(declarator) = self.nodes.kind(declaration)
            && declarator.id.get_binding_identifier().is_some()
            && declarator.type_annotation.is_none()
            && self.declared_before(declarator.span, symbol, location)
            && let Some(init) = &declarator.init
        {
            let location = Location {
                span: declarator.span,
                scope: self.scoping.symbol_scope_id(symbol),
                node: declarator.node_id.get(),
            };
            return self.evaluate(init, location);
        }
        Evaluated::default()
    }

    /// The symbol an entity name such as `a`, `E.A`, `N.E.A` or `E["A"]` reads.
    fn resolve(&self, expression: &Expression<'a>, scope: ScopeId) -> Option<SymbolId> {
        match expression.without_parentheses() {
            Expression::Identifier(id) => self.lookup(&id.name, scope),
            Expression::StaticMemberExpression(member) => {
                self.member_in(self.resolve(&member.object, scope)?, &member.property.name)
            }
            Expression::ComputedMemberExpression(member) => {
                let name = match &member.expression {
                    Expression::StringLiteral(s) => s.value.as_str()?,
                    Expression::TemplateLiteral(t) if t.expressions.is_empty() => {
                        t.quasis.first()?.value.cooked?.as_str()?
                    }
                    _ => return None,
                };
                // Only an enum is read by element access.
                let symbol = self.resolve(&member.object, scope)?;
                let enumeration = self
                    .scoping
                    .symbol_flags(symbol)
                    .intersects(SymbolFlags::Enum);
                enumeration.then(|| self.member_in(symbol, name)).flatten()
            }
            _ => None,
        }
    }

    /// TypeScript's name resolution from `scope` outwards: a scope's own names, then what the
    /// other declarations of the enum or namespace whose body it is export.
    fn lookup(&self, name: &str, scope: ScopeId) -> Option<SymbolId> {
        self.scoping.scope_ancestors(scope).find_map(|scope| {
            if let Some(symbol) = self.scoping.get_binding(scope, name.into()) {
                return Some(symbol);
            }
            let container = match self.nodes.kind(self.scoping.get_node_id(scope)) {
                AstKind::TSEnumBody(_) => {
                    match self.nodes.parent_kind(self.scoping.get_node_id(scope)) {
                        AstKind::TSEnumDeclaration(e) => e.id.symbol_id.get(),
                        _ => None,
                    }
                }
                AstKind::TSNamespaceDeclaration(n) => n.id.symbol_id.get(),
                _ => None,
            }?;
            self.member_in(container, name)
                .filter(|&member| self.is_member(member))
        })
    }

    /// Whether another declaration of a merged enum or namespace shares `symbol`: an enum member,
    /// or what a namespace exports.
    fn is_member(&self, symbol: SymbolId) -> bool {
        let declaration = self.scoping.symbol_declaration(symbol);
        self.scoping
            .symbol_flags(symbol)
            .contains(SymbolFlags::EnumMember)
            || (self.nodes.ancestor_kinds(declaration).take(2))
                .any(|kind| matches!(kind, AstKind::ExportDeclaration(_)))
    }

    /// `isBlockScopedNameDeclaredBeforeUse`: `declaration` comes before the use, or the use runs
    /// later, inside the scope that declares `symbol` (`isUsedInFunctionOrInstanceProperty`).
    fn declared_before(&self, declaration: Span, symbol: SymbolId, location: Location) -> bool {
        if declaration.end <= location.span.start {
            return true;
        }
        let container = self
            .scoping
            .get_node_id(self.scoping.symbol_scope_id(symbol));
        let mut child = location.node;
        for id in self.nodes.ancestor_ids(location.node) {
            if id == container {
                return false;
            }
            match self.nodes.kind(id) {
                // A function called where it is written runs at once.
                AstKind::Function(_) | AstKind::ArrowFunctionExpression(_) if !self.invoked(id) => {
                    return true;
                }
                AstKind::StaticBlock(_) => return declaration.start < location.span.start,
                // An instance property's initializer runs when the class is constructed.
                AstKind::PropertyDefinition(property)
                    if !property.r#static
                        && (property.value.as_ref())
                            .is_some_and(|value| value.span() == self.nodes.kind(child).span()) =>
                {
                    return true;
                }
                _ => {}
            }
            child = id;
        }
        false
    }

    /// `getImmediatelyInvokedFunctionExpression`: whether `function` is called where it is
    /// written, through parentheses.
    fn invoked(&self, function: NodeId) -> bool {
        let mut callee = self.nodes.kind(function).span();
        for kind in self.nodes.ancestor_kinds(function) {
            match kind {
                AstKind::ParenthesizedExpression(parenthesized) => callee = parenthesized.span,
                AstKind::CallExpression(call) => return call.callee.span() == callee,
                _ => return false,
            }
        }
        false
    }

    /// The member `name` of the enum or namespace `symbol`, from any of its declarations.
    fn member_in(&self, symbol: SymbolId, name: &str) -> Option<SymbolId> {
        let flags = self.scoping.symbol_flags(symbol);
        if !flags
            .intersects(SymbolFlags::Enum | SymbolFlags::ValueModule | SymbolFlags::NamespaceModule)
        {
            return None;
        }
        self.scoping
            .symbol_declarations(symbol)
            .find_map(|declaration| {
                let scope = match self.nodes.kind(declaration) {
                    AstKind::TSEnumDeclaration(e) => e.body.scope_id(),
                    AstKind::TSNamespaceDeclaration(n) => n.scope_id(),
                    _ => return None,
                };
                self.scoping.get_binding(scope, name.into())
            })
    }
}

/// A number operator, as JavaScript computes it.
fn arithmetic(operator: BinaryOperator, l: f64, r: f64) -> Option<f64> {
    let shift = to_int32(r).cast_unsigned() & 31;
    Some(match operator {
        BinaryOperator::BitwiseOR => f64::from(to_int32(l) | to_int32(r)),
        BinaryOperator::BitwiseAnd => f64::from(to_int32(l) & to_int32(r)),
        BinaryOperator::BitwiseXOR => f64::from(to_int32(l) ^ to_int32(r)),
        BinaryOperator::ShiftLeft => f64::from(to_int32(l).wrapping_shl(shift)),
        BinaryOperator::ShiftRight => f64::from(to_int32(l) >> shift),
        BinaryOperator::ShiftRightZeroFill => f64::from(to_int32(l).cast_unsigned() >> shift),
        BinaryOperator::Multiplication => l * r,
        BinaryOperator::Division => l / r,
        BinaryOperator::Addition => l + r,
        BinaryOperator::Subtraction => l - r,
        BinaryOperator::Remainder => l % r,
        // Rust gives `1` where JavaScript gives `NaN`.
        #[expect(clippy::float_cmp, reason = "exactly one")]
        BinaryOperator::Exponential => {
            if r.is_nan() || (l.abs() == 1.0 && r.is_infinite()) {
                f64::NAN
            } else {
                l.powf(r)
            }
        }
        _ => return None,
    })
}

/// ECMAScript's `ToInt32`.
fn to_int32(n: f64) -> i32 {
    if !n.is_finite() {
        return 0;
    }
    let modulo = n.trunc().rem_euclid(4_294_967_296.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number in 0..2^32"
    )]
    (modulo as u32).cast_signed()
}

/// `"" + value`.
fn text(value: Constant) -> String {
    match value {
        Constant::Number(n) => n.to_js_string(),
        Constant::String(s) => s,
    }
}
