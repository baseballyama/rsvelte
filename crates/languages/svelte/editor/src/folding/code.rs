//! The folds of a component's JavaScript and TypeScript, where TypeScript's language service
//! outlines it.

use oxc_ast::ast::{
    ArrayExpression, ArrayPattern, ArrowFunctionBody, ArrowFunctionExpression, BlockStatement,
    CallExpression, ClassBody, Comment, ExportFromDeclaration, ExportNamedDeclaration,
    FormalParameters, Function, FunctionBody, ImportDeclaration, ObjectExpression, ObjectPattern,
    Program, Statement, SwitchCase, SwitchStatement, TSEnumBody, TSInterfaceBody, TSModuleBlock,
    TSTupleType, TSTypeLiteral, TemplateLiteral,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::GetSpan;
use oxc_syntax::scope::ScopeFlags;
use rsvelte_kernel::source::positions::{LineIndex, Span};
use rsvelte_svelte_syntax::syntax_tree::Component;
use rsvelte_typescript_tree::node_span;

use super::{FoldingKind, FoldingRange, line};

/// The folds of the scripts, then of the markup's expressions.
pub(super) fn folds(component: &Component, text: &str, lines: &LineIndex) -> Vec<FoldingRange> {
    let mut code = Code {
        text,
        lines,
        ranges: Vec::new(),
    };
    let tree = &component.javascript;
    for (_, program) in tree.programs() {
        code.imports(program);
        code.comments(&program.comments);
        code.visit_program(program);
    }
    for (_, expression) in tree.expressions() {
        code.visit_expression(expression);
    }
    for (_, declaration) in tree.declarations() {
        code.visit_variable_declaration(declaration);
    }
    code.ranges
}

struct Code<'a> {
    text: &'a str,
    lines: &'a LineIndex,
    ranges: Vec<FoldingRange>,
}

impl Code<'_> {
    fn add(&mut self, span: Span, kind: Option<FoldingKind>) {
        let start_line = line(self.lines, span.start_offset);
        let last = line(self.lines, span.end_offset);
        // The line of a bracket that ends the range stays in view.
        let closes = kind.is_none() && span.text(self.text).ends_with(['}', ']', ')', '`', '>']);
        let end_line = if closes { last.saturating_sub(1) } else { last };
        if start_line < end_line {
            self.ranges.push(FoldingRange {
                start_line,
                end_line,
                kind,
            });
        }
    }

    fn node(&mut self, node: &impl GetSpan) {
        self.add(node_span(node), None);
    }

    /// The body of a function, from its parameters where they take more than one line.
    fn body(&mut self, parameters: &FormalParameters<'_>, body: &FunctionBody<'_>) {
        let parameters = node_span(parameters);
        let body = node_span(body);
        let line_of = |offset| line(self.lines, offset);
        let apart = line_of(parameters.start_offset) < line_of(parameters.end_offset);
        let start = if apart { parameters } else { body }.start_offset;
        self.add(Span::new(start, body.end_offset), None);
    }

    /// The names of an import or export, up to the line before `end`, where its braces close.
    fn names(&mut self, statement: Span, end: u32) {
        let start_line = line(self.lines, statement.start_offset);
        let end_line = line(self.lines, end).saturating_sub(1);
        if start_line < end_line {
            self.ranges.push(FoldingRange {
                start_line,
                end_line,
                kind: None,
            });
        }
    }

    /// Imports in a row fold as one range.
    fn imports(&mut self, program: &Program<'_>) {
        let runs = (program.body).chunk_by(|a, b| {
            [a, b]
                .iter()
                .all(|s| matches!(s, Statement::ImportDeclaration(_)))
        });
        for run in runs {
            if let [first, .., last] = run {
                let span = Span::new(node_span(first).start_offset, node_span(last).end_offset);
                self.add(span, Some(FoldingKind::Imports));
            }
        }
    }

    /// Each block comment, each run of line comments before one token, and each `//#region` up to
    /// its end.
    fn comments(&mut self, comments: &[Comment]) {
        let mut regions = Vec::new();
        // The run's token and span.
        let mut run: Option<(u32, Span)> = None;
        for comment in comments {
            let span = node_span(comment);
            let marker = (comment.is_line())
                .then(|| region(span.text(self.text)))
                .flatten();
            let token = (comment.is_line() && comment.is_leading() && marker.is_none())
                .then_some(comment.attached_to);
            match &mut run {
                Some((before, so_far)) if token == Some(*before) => {
                    so_far.end_offset = span.end_offset;
                }
                _ => {
                    if let Some((_, so_far)) = run {
                        self.add(so_far, Some(FoldingKind::Comment));
                    }
                    run = token.map(|token| (token, span));
                }
            }
            match marker {
                Some(Region::Start) => regions.push(span.start_offset),
                Some(Region::End) => {
                    if let Some(start) = regions.pop() {
                        let region = Span::new(start, span.end_offset);
                        self.add(region, Some(FoldingKind::Region));
                    }
                }
                None if comment.is_block() => self.add(span, Some(FoldingKind::Comment)),
                None => {}
            }
        }
        if let Some((_, run)) = run {
            self.add(run, Some(FoldingKind::Comment));
        }
    }
}

enum Region {
    Start,
    End,
}

/// Whether the line comment `text` starts or ends a region.
fn region(text: &str) -> Option<Region> {
    let text = text.trim_start_matches("//").trim();
    if text.starts_with("#region") {
        Some(Region::Start)
    } else {
        text.starts_with("#endregion").then_some(Region::End)
    }
}

impl<'a> Visit<'a> for Code<'_> {
    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        if let Some(body) = &it.body {
            self.body(&it.params, body);
        }
        walk::walk_function(self, it, flags);
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        match &it.body {
            ArrowFunctionBody::FunctionBody(body) => self.body(&it.params, body),
            body => self.node(body),
        }
        walk::walk_arrow_function_expression(self, it);
    }

    fn visit_block_statement(&mut self, it: &BlockStatement<'a>) {
        self.node(it);
        walk::walk_block_statement(self, it);
    }

    fn visit_class_body(&mut self, it: &ClassBody<'a>) {
        self.node(it);
        walk::walk_class_body(self, it);
    }

    fn visit_switch_statement(&mut self, it: &SwitchStatement<'a>) {
        let end = node_span(it).end_offset;
        let start = node_span(&it.discriminant).end_offset;
        self.add(Span::new(start, end), None);
        walk::walk_switch_statement(self, it);
    }

    fn visit_switch_case(&mut self, it: &SwitchCase<'a>) {
        if !it.consequent.is_empty() {
            let span = node_span(it);
            let start =
                (it.test.as_ref()).map_or(span.start_offset, |test| node_span(test).end_offset);
            self.add(Span::new(start, span.end_offset), None);
        }
        walk::walk_switch_case(self, it);
    }

    fn visit_object_expression(&mut self, it: &ObjectExpression<'a>) {
        self.node(it);
        walk::walk_object_expression(self, it);
    }

    fn visit_array_expression(&mut self, it: &ArrayExpression<'a>) {
        self.node(it);
        walk::walk_array_expression(self, it);
    }

    fn visit_object_pattern(&mut self, it: &ObjectPattern<'a>) {
        self.node(it);
        walk::walk_object_pattern(self, it);
    }

    fn visit_array_pattern(&mut self, it: &ArrayPattern<'a>) {
        self.node(it);
        walk::walk_array_pattern(self, it);
    }

    fn visit_template_literal(&mut self, it: &TemplateLiteral<'a>) {
        self.node(it);
        walk::walk_template_literal(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if !it.arguments.is_empty() {
            let start = node_span(&it.callee).end_offset;
            self.add(Span::new(start, node_span(it).end_offset), None);
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        self.names(node_span(it), node_span(&it.source).start_offset);
        walk::walk_import_declaration(self, it);
    }

    fn visit_export_named_declaration(&mut self, it: &ExportNamedDeclaration<'a>) {
        let span = node_span(it);
        self.names(span, span.end_offset);
        walk::walk_export_named_declaration(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        self.names(node_span(it), node_span(&it.source).start_offset);
        walk::walk_export_from_declaration(self, it);
    }

    fn visit_ts_interface_body(&mut self, it: &TSInterfaceBody<'a>) {
        self.node(it);
        walk::walk_ts_interface_body(self, it);
    }

    fn visit_ts_enum_body(&mut self, it: &TSEnumBody<'a>) {
        self.node(it);
        walk::walk_ts_enum_body(self, it);
    }

    fn visit_ts_module_block(&mut self, it: &TSModuleBlock<'a>) {
        self.node(it);
        walk::walk_ts_module_block(self, it);
    }

    fn visit_ts_type_literal(&mut self, it: &TSTypeLiteral<'a>) {
        self.node(it);
        walk::walk_ts_type_literal(self, it);
    }

    fn visit_ts_tuple_type(&mut self, it: &TSTupleType<'a>) {
        self.node(it);
        walk::walk_ts_tuple_type(self, it);
    }
}
