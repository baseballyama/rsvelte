//! The `ESTree` nodes of an expression around the cursor, as the compiler leaves them: oxc's nodes
//! but those acorn has no node for, such as parentheses and the parameter around a pattern, and
//! without TypeScript, which the compiler takes out of the markup's expressions.

use oxc_ast::AstKind;
use oxc_ast_visit::Visit;
use oxc_span::GetSpan;
use rsvelte_kernel::source::positions::Span;

use super::Walk;

/// Takes the nodes of `node` around the cursor, from `node` in; whether `node` holds it.
pub(super) fn walk<'a, N>(node: &N, outer: &mut Walk<'_>) -> bool
where
    N: Visited<'a>,
{
    let before = outer.found.len();
    let mut nodes = Nodes {
        outer,
        depth: 0,
        nearest: 0,
        counted: Vec::new(),
        left: false,
    };
    node.visited(&mut nodes);
    outer.found.len() > before
}

/// A node a walk can start from.
pub(super) trait Visited<'a> {
    fn visited(&self, nodes: &mut Nodes<'_, '_>);
}

macro_rules! visited {
    ($($node:ty => $method:ident),* $(,)?) => {
        $(impl<'a> Visited<'a> for $node {
            fn visited(&self, nodes: &mut Nodes<'_, '_>) {
                nodes.$method(self);
            }
        })*
    };
}

visited! {
    oxc_ast::ast::Expression<'a> => visit_expression,
    oxc_ast::ast::BindingPattern<'a> => visit_binding_pattern,
    oxc_ast::ast::FormalParameter<'a> => visit_formal_parameter,
    oxc_ast::ast::FormalParameterRest<'a> => visit_formal_parameter_rest,
    oxc_ast::ast::VariableDeclaration<'a> => visit_variable_declaration,
}

pub(super) struct Nodes<'w, 'o> {
    outer: &'w mut Walk<'o>,
    /// How many counted nodes the visitor is inside.
    depth: usize,
    /// The depth of the innermost node taken.
    nearest: usize,
    /// Whether each node the visitor is inside counts as an `ESTree` node.
    counted: Vec<bool>,
    /// Whether the visitor has left the innermost node taken, after which it takes none.
    left: bool,
}

impl Nodes<'_, '_> {
    /// Whether acorn has a node for `kind`.
    const fn counts(kind: &AstKind<'_>) -> bool {
        match kind {
            AstKind::ParenthesizedExpression(_)
            | AstKind::TSAsExpression(_)
            | AstKind::TSSatisfiesExpression(_)
            | AstKind::TSNonNullExpression(_)
            | AstKind::TSTypeAssertion(_)
            | AstKind::TSInstantiationExpression(_)
            | AstKind::FormalParameters(_)
            | AstKind::CatchParameter(_)
            | AstKind::Elision(_)
            | AstKind::TSParenthesizedType(_) => false,
            // A parameter is its pattern, unless a default value makes it an assignment.
            AstKind::FormalParameter(parameter) => parameter.initializer.is_some(),
            _ => true,
        }
    }
}

impl<'a> Visit<'a> for Nodes<'_, '_> {
    // The compiler drops types, type arguments and type parameters, with all they hold.
    fn visit_ts_type(&mut self, _it: &oxc_ast::ast::TSType<'a>) {}

    fn visit_ts_type_annotation(&mut self, _it: &oxc_ast::ast::TSTypeAnnotation<'a>) {}

    fn visit_ts_type_parameter_instantiation(
        &mut self,
        _it: &oxc_ast::ast::TSTypeParameterInstantiation<'a>,
    ) {
    }

    fn visit_ts_type_parameter_declaration(
        &mut self,
        _it: &oxc_ast::ast::TSTypeParameterDeclaration<'a>,
    ) {
    }

    // `ESTree` writes `import.meta` and `new.target` with an identifier on each side of the dot.
    fn visit_import_meta(&mut self, it: &oxc_ast::ast::ImportMeta) {
        self.meta_property(it.span, "import", "meta");
    }

    fn visit_new_target(&mut self, it: &oxc_ast::ast::NewTarget) {
        self.meta_property(it.span, "new", "target");
    }

    fn enter_node(&mut self, kind: AstKind<'a>) {
        let counted = Self::counts(&kind);
        self.counted.push(counted);
        if counted {
            self.enter(kind.span());
        }
    }

    fn leave_node(&mut self, _kind: AstKind<'a>) {
        if self.counted.pop() == Some(true) {
            self.leave();
        }
    }
}

impl Nodes<'_, '_> {
    fn enter(&mut self, span: oxc_span::Span) {
        self.depth += 1;
        let span = Span::new(span.start, span.end);
        if !self.left && self.depth == self.nearest + 1 && self.outer.enter(span) {
            self.nearest = self.depth;
        }
    }

    const fn leave(&mut self) {
        self.left |= self.nearest > 0 && self.depth == self.nearest;
        self.depth -= 1;
    }

    fn meta_property(&mut self, span: oxc_span::Span, meta: &str, property: &str) {
        self.enter(span);
        for (start, end) in [
            (span.start, span.start + meta.len() as u32),
            (span.end - property.len() as u32, span.end),
        ] {
            self.enter(oxc_span::Span::new(start, end));
            self.leave();
        }
        self.leave();
    }
}
