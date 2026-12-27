//! The comments TypeScript's emit removes with what it erases, and those its printer leaves out.

use oxc_ast::Comment;
use oxc_ast::ast::{
    Argument, ArrayExpression, CallExpression, ClassBody, ClassElement, CommentNewlines,
    CommentPosition, FormalParameters, FunctionBody, NewExpression, ObjectExpression, Program,
    Statement, StaticBlock, TSAsExpression, TSClassImplements, TSEnumDeclaration,
    TSNamespaceDeclaration, TSNamespaceDeclarationBody, TSSatisfiesExpression, TSThisParameter,
    TSTypeAnnotation, TSTypeAssertion, TSTypeParameterDeclaration, TSTypeParameterInstantiation,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};

use crate::instantiation::Instantiation;
use crate::strip::{is_erased_statement, is_type_only_element};

/// The comments TypeScript's emit removes.
///
/// With a declaration it erases goes each comment inside one, before it back to the previous
/// token, or after it on its line. A file or a function body keeps a header: its first comments,
/// which a blank line separates from what follows. With the types it erases inside kept code go
/// the comments inside them and before them. Its printer also leaves out a comment after the
/// opening brace of a body, a class or a literal laid out over lines, a comment before a class's
/// closing brace on its own line, and a comment after the trailing comma of arguments or
/// parameters.
#[derive(Debug, Default)]
pub struct ErasedComments {
    /// The erased declarations that no other erased declaration holds, in source order.
    declarations: Vec<Span>,
    /// The starts of the erased first statements of the file and of the function bodies.
    bodies: Vec<u32>,
    /// The erased types in kept code that no other erased type holds.
    types: Vec<Span>,
    /// The ends of the opening brackets whose comment on the same line TypeScript leaves out.
    opens: Vec<u32>,
    /// The starts of the closing braces of classes, which drop a comment on its own line before
    /// them.
    class_ends: Vec<u32>,
    /// Per static block, the end of `static` and the start of its body, with only `{` between.
    static_opens: Vec<(u32, u32)>,
    /// Per argument or parameter list, the end of its last item and the start of its `)`.
    list_tails: Vec<(u32, u32)>,
    /// Per enum member, its end and the start of the next member or of the enum's `}`, which hold
    /// its comma: a comment after the comma goes, and one before it stays.
    member_tails: Vec<(u32, u32)>,
    /// Per enum or namespace, from the end of its name through its `{`.
    heads: Vec<Span>,
    /// Per enum or namespace body, its `{` and the start of its first item: TypeScript's function
    /// for it starts a line, which drops a comment on the line of the `{`.
    brace_lines: Vec<(u32, u32)>,
    /// The namespaces TypeScript emits, whose comments stay as the erasure keeps their code.
    instantiation: Instantiation,
}

impl ErasedComments {
    #[must_use]
    pub fn new(program: &Program<'_>) -> Self {
        let mut erased = Self {
            instantiation: Instantiation::new(program),
            ..Self::default()
        };
        if program.directives.is_empty() {
            erased.body(&program.body);
        }
        erased.visit_program(program);
        erased.bodies.sort_unstable();
        erased.types.sort_unstable_by_key(|span| span.start);
        erased.opens.sort_unstable();
        erased.class_ends.sort_unstable();
        erased.static_opens.sort_unstable();
        erased.list_tails.sort_unstable();
        erased.member_tails.sort_unstable();
        erased.heads.sort_unstable_by_key(|span| span.start);
        erased.brace_lines.sort_unstable();
        erased
    }

    /// The comments of `program` that its emit keeps.
    pub fn kept<'c>(
        &self,
        program: &'c Program<'_>,
    ) -> impl Iterator<Item = &'c Comment> + use<'c, '_> {
        let text = program.source_text;
        let headers: Vec<Span> = (self.bodies.iter())
            .flat_map(|&start| header(&program.comments, text, start))
            .collect();
        (program.comments.iter()).filter(move |c| headers.contains(&c.span) || !self.erases(c))
    }

    fn erases(&self, comment: &Comment) -> bool {
        let at = comment.attached_to;
        within(&self.declarations, comment.span)
            || within(&self.types, comment.span)
            || within(&self.heads, comment.span)
            || (!comment.newlines.contains(CommentNewlines::Leading)
                && between(&self.brace_lines, comment.span.start))
            || match comment.position {
                CommentPosition::Leading => {
                    self.starts(at)
                        || self.types.binary_search_by_key(&at, |t| t.start).is_ok()
                        || (comment.newlines.contains(CommentNewlines::Leading)
                            && self.class_ends.binary_search(&at).is_ok())
                        || between(&self.list_tails, at)
                }
                CommentPosition::Trailing => {
                    (self.declarations)
                        .binary_search_by_key(&at, |d| d.end)
                        .is_ok()
                        || (comment.newlines.contains(CommentNewlines::Trailing)
                            && (self.opens.binary_search(&at).is_ok()
                                || between(&self.static_opens, at)))
                        || between(&self.list_tails, at)
                        || between(&self.member_tails, at)
                }
            }
    }

    /// Notes the tail of a call's or a `new`'s arguments, whose `)` ends the expression.
    fn arguments(&mut self, arguments: &[Argument<'_>], end: u32) {
        if let Some(last) = arguments.last() {
            self.list_tails.push((last.span().end, end - 1));
        }
    }

    /// Notes a body whose header TypeScript would keep: one that starts with an erased statement.
    fn body(&mut self, statements: &[Statement<'_>]) {
        if let Some(first) = statements.first().filter(|s| self.erases_statement(s)) {
            self.bodies.push(first.span().start);
        }
    }

    /// Whether TypeScript's emit removes `statement`, as the module's erasure does.
    fn erases_statement(&self, statement: &Statement<'_>) -> bool {
        is_erased_statement(statement) && !self.instantiation.instantiates(statement)
    }

    fn starts(&self, at: u32) -> bool {
        (self.declarations)
            .binary_search_by_key(&at, |d| d.start)
            .is_ok()
    }
}

/// Whether `comment` lies inside one of `spans`, which are sorted and do not nest.
fn within(spans: &[Span], comment: Span) -> bool {
    let inside = spans.partition_point(|s| s.start <= comment.start);
    inside > 0 && comment.end <= spans[inside - 1].end
}

/// Whether `at` lies strictly inside one of `gaps`, which are sorted and do not overlap: a comment
/// attached there follows the one token a gap holds, such as a trailing comma.
fn between(gaps: &[(u32, u32)], at: u32) -> bool {
    let next = gaps.partition_point(|&(from, _)| from < at);
    next > 0 && at < gaps[next - 1].1
}

/// TypeScript's detached comments: the leading comments of the statement at `start` up to the
/// first blank line, if a blank line follows them.
fn header(comments: &[Comment], text: &str, start: u32) -> Vec<Span> {
    let blank = |from: u32, to: u32| text[from as usize..to as usize].matches('\n').count() >= 2;
    let leading = comments
        .iter()
        .filter(|c| c.position == CommentPosition::Leading && c.attached_to == start);
    let mut group: Vec<Span> = Vec::new();
    for comment in leading {
        if group
            .last()
            .is_some_and(|last| blank(last.end, comment.span.start))
        {
            break;
        }
        group.push(comment.span);
    }
    match group.last() {
        Some(last) if blank(last.end, start) => group,
        _ => Vec::new(),
    }
}

impl<'a> Visit<'a> for ErasedComments {
    fn visit_statement(&mut self, it: &Statement<'a>) {
        if self.erases_statement(it) {
            self.declarations.push(it.span());
        } else {
            walk::walk_statement(self, it);
        }
    }

    fn visit_class_element(&mut self, it: &ClassElement<'a>) {
        if is_type_only_element(it) {
            self.declarations.push(it.span());
        } else {
            walk::walk_class_element(self, it);
        }
    }

    fn visit_function_body(&mut self, it: &FunctionBody<'a>) {
        if it.directives.is_empty() {
            self.body(&it.statements);
        }
        // An arrow's expression body, which is its only statement, has no brace.
        if it.statements.first().map(GetSpan::span) != Some(it.span) {
            self.opens.push(it.span.start + 1);
        }
        walk::walk_function_body(self, it);
    }

    fn visit_ts_enum_declaration(&mut self, it: &TSEnumDeclaration<'a>) {
        let body = it.body.span;
        self.heads.push(Span::new(it.id.span.end, body.start + 1));
        let members = &it.body.members;
        let first = members
            .first()
            .map_or(body.end - 1, |member| member.span.start);
        self.brace_lines.push((body.start, first));
        let starts = members.iter().skip(1).map(|member| member.span.start);
        for (member, next) in members.iter().zip(starts.chain([body.end - 1])) {
            self.member_tails.push((member.span.end, next));
        }
        walk::walk_ts_enum_declaration(self, it);
    }

    fn visit_ts_namespace_declaration(&mut self, it: &TSNamespaceDeclaration<'a>) {
        match &it.body {
            TSNamespaceDeclarationBody::TSModuleBlock(block) => {
                self.heads
                    .push(Span::new(it.id.span.end, block.span.start + 1));
                let first = (block.body.first()).map_or(block.span.end - 1, |s| s.span().start);
                self.brace_lines.push((block.span.start, first));
            }
            // The rest of a dotted name, `namespace A.B`, heads the inner declaration.
            TSNamespaceDeclarationBody::TSNamespaceDeclaration(inner) => {
                self.heads.push(Span::new(it.id.span.end, inner.span.start));
            }
        }
        walk::walk_ts_namespace_declaration(self, it);
    }

    fn visit_class_body(&mut self, it: &ClassBody<'a>) {
        self.opens.push(it.span.start + 1);
        self.class_ends.push(it.span.end - 1);
        walk::walk_class_body(self, it);
    }

    fn visit_static_block(&mut self, it: &StaticBlock<'a>) {
        let body = it
            .body
            .first()
            .map_or(it.span.end - 1, |first| first.span().start);
        self.static_opens
            .push((it.span.start + "static".len() as u32, body));
        walk::walk_static_block(self, it);
    }

    fn visit_object_expression(&mut self, it: &ObjectExpression<'a>) {
        self.opens.push(it.span.start + 1);
        walk::walk_object_expression(self, it);
    }

    fn visit_array_expression(&mut self, it: &ArrayExpression<'a>) {
        self.opens.push(it.span.start + 1);
        walk::walk_array_expression(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        self.arguments(&it.arguments, it.span.end);
        walk::walk_call_expression(self, it);
    }

    fn visit_new_expression(&mut self, it: &NewExpression<'a>) {
        self.arguments(&it.arguments, it.span.end);
        walk::walk_new_expression(self, it);
    }

    fn visit_formal_parameters(&mut self, it: &FormalParameters<'a>) {
        let last = (it.rest.as_ref().map(|rest| rest.span))
            .or_else(|| it.items.last().map(|item| item.span));
        if let Some(last) = last {
            self.list_tails.push((last.end, it.span.end - 1));
        }
        walk::walk_formal_parameters(self, it);
    }

    fn visit_ts_type_annotation(&mut self, it: &TSTypeAnnotation<'a>) {
        self.types.push(it.span);
    }

    fn visit_ts_type_parameter_declaration(&mut self, it: &TSTypeParameterDeclaration<'a>) {
        self.types.push(it.span);
    }

    fn visit_ts_type_parameter_instantiation(&mut self, it: &TSTypeParameterInstantiation<'a>) {
        self.types.push(it.span);
    }

    fn visit_ts_this_parameter(&mut self, it: &TSThisParameter<'a>) {
        self.types.push(it.span);
    }

    fn visit_ts_class_implements(&mut self, it: &TSClassImplements<'a>) {
        self.types.push(it.span);
    }

    fn visit_ts_as_expression(&mut self, it: &TSAsExpression<'a>) {
        self.visit_expression(&it.expression);
        self.types.push(it.type_annotation.span());
    }

    fn visit_ts_satisfies_expression(&mut self, it: &TSSatisfiesExpression<'a>) {
        self.visit_expression(&it.expression);
        self.types.push(it.type_annotation.span());
    }

    fn visit_ts_type_assertion(&mut self, it: &TSTypeAssertion<'a>) {
        self.types.push(it.type_annotation.span());
        self.visit_expression(&it.expression);
    }
}
