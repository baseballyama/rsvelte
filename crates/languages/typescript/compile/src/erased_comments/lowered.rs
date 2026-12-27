//! The comments of an enum or a namespace that the function TypeScript lowers it to has no place
//! for.

use oxc_ast::Comment;
use oxc_ast::ast::{
    CommentNewlines, CommentPosition, Program, TSEnumDeclaration, TSNamespaceDeclaration,
    TSNamespaceDeclarationBody,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};

use super::{between, within};

/// TypeScript writes `(function (E) {` on a line of its own, then each member or statement on its
/// own line. That leaves out a comment between the name and the body, one on the line of the `{`,
/// and one after a member's comma.
#[derive(Debug, Default)]
pub(crate) struct LoweredComments {
    /// Per enum member, its end and the start of the next member or of the enum's `}`, which hold
    /// its comma: a comment after the comma goes, and one before it stays.
    member_tails: Vec<(u32, u32)>,
    /// Per enum or namespace, from the end of its name through its `{`.
    heads: Vec<Span>,
    /// Per enum or namespace body, its `{` and the start of its first item.
    brace_lines: Vec<(u32, u32)>,
}

impl LoweredComments {
    /// The enums and namespaces of `program`, for a host that reads no other erased comments.
    #[must_use]
    pub(crate) fn new(program: &Program<'_>) -> Self {
        let mut lowered = Self::default();
        Collector(&mut lowered).visit_program(program);
        lowered.sort();
        lowered
    }

    /// Whether the emit leaves out `comment`.
    pub(crate) fn leaves_out(&self, comment: &Comment) -> bool {
        within(&self.heads, comment.span)
            || (!comment.newlines.contains(CommentNewlines::Leading)
                && between(&self.brace_lines, comment.span.start))
            || (comment.position == CommentPosition::Trailing
                && between(&self.member_tails, comment.attached_to))
    }

    pub(crate) fn sort(&mut self) {
        self.member_tails.sort_unstable();
        self.heads.sort_unstable_by_key(|span| span.start);
        self.brace_lines.sort_unstable();
    }

    pub(crate) fn enum_declaration(&mut self, it: &TSEnumDeclaration<'_>) {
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
    }

    pub(crate) fn namespace_declaration(&mut self, it: &TSNamespaceDeclaration<'_>) {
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
    }
}

struct Collector<'l>(&'l mut LoweredComments);

impl<'a> Visit<'a> for Collector<'_> {
    fn visit_ts_enum_declaration(&mut self, it: &TSEnumDeclaration<'a>) {
        self.0.enum_declaration(it);
        walk::walk_ts_enum_declaration(self, it);
    }

    fn visit_ts_namespace_declaration(&mut self, it: &TSNamespaceDeclaration<'a>) {
        self.0.namespace_declaration(it);
        walk::walk_ts_namespace_declaration(self, it);
    }
}
