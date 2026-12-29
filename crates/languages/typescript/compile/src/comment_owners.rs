//! Hands the comments of the nodes an emit replaced to what stands in their place.

use oxc_ast::ast::{CommentPlacement, Program};
use oxc_ast::{AstKind, Comment};
use oxc_ast_visit::Visit;
use oxc_span::{GetSpan, Span};
use oxc_syntax::node::NodeId;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use crate::erased_comments::header;

/// The span of the node each comment of a program belongs to, before the emit changes the tree.
///
/// oxc's printer writes a comment with the node that owns it. The emit builds a node at the span
/// of the one it replaces, as TypeScript's `setTextRange` does, but the new node owns nothing.
pub(crate) struct CommentOwners {
    /// Per comment, in the program's order.
    spans: Vec<Option<Span>>,
    /// The comments TypeScript keeps at the head of the file also where it erases the statement
    /// they lead.
    header: Vec<Span>,
}

impl CommentOwners {
    pub(crate) fn new(program: &Program<'_>) -> Self {
        let mut spans = Spans::of_owners(&program.comments);
        if !program.comments.is_empty() {
            spans.visit_program(program);
        }
        let span = |comment: &Comment| spans.spans.get(&comment.node_id.get()?).copied();
        Self {
            spans: program.comments.iter().map(span).collect(),
            header: match program.body.first() {
                Some(first) if program.directives.is_empty() => {
                    header(&program.comments, program.source_text, first.span().start)
                }
                _ => Vec::new(),
            },
        }
    }

    /// Gives each comment whose owner is gone from `program` to the node at the owner's place, or
    /// the file's header to its first statement.
    pub(crate) fn hand_over(self, program: &Program<'_>) {
        if self.spans.is_empty() {
            return;
        }
        let mut kept = Spans::of_owners(&program.comments);
        kept.visit_program(program);
        let mut lost = (program.comments.iter().zip(self.spans))
            .filter(|(comment, _)| {
                (comment.node_id.get()).is_none_or(|owner| !kept.spans.contains_key(&owner))
            })
            .filter_map(|(comment, place)| Some(Lost::new(comment, place?)))
            .collect::<Vec<_>>();
        if lost.is_empty() {
            return;
        }
        lost.sort_by_key(|lost| lost.place.start);
        let mut heirs = Heirs { program, lost };
        heirs.visit_program(program);
        let Some(first) = program.body.first() else {
            return;
        };
        heirs
            .lost
            .retain(|lost| !lost.found && self.header.contains(&lost.comment.span));
        for lost in &mut heirs.lost {
            lost.place = first.span();
        }
        heirs.visit_statement(first);
    }
}

/// The spans of the nodes that own a comment.
struct Spans {
    owned: FxHashSet<NodeId>,
    spans: FxHashMap<NodeId, Span>,
}

impl Spans {
    /// To find the spans of the nodes that own `comments`.
    fn of_owners(comments: &[Comment]) -> Self {
        let mut owned = FxHashSet::with_capacity_and_hasher(comments.len(), FxBuildHasher);
        owned.extend(comments.iter().filter_map(|comment| comment.node_id.get()));
        Self {
            spans: FxHashMap::with_capacity_and_hasher(owned.len(), FxBuildHasher),
            owned,
        }
    }
}

impl<'a> Visit<'a> for Spans {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        let id = kind.node_id();
        // A node the emit built has no ID of its own.
        if (id != NodeId::DUMMY || matches!(kind, AstKind::Program(_))) && self.owned.contains(&id)
        {
            self.spans.entry(id).or_insert_with(|| kind.span());
        }
    }
}

/// A comment whose owner, which stood at `place`, is gone.
struct Lost<'p> {
    comment: &'p Comment,
    place: Span,
    /// The node the visit is in that has taken the comment.
    inside: Option<NodeId>,
    found: bool,
}

impl<'p> Lost<'p> {
    const fn new(comment: &'p Comment, place: Span) -> Self {
        Self {
            comment,
            place,
            inside: None,
            found: false,
        }
    }
}

/// Finds the outermost node at each lost owner's place: the first one for a comment before the
/// owner or inside it, and the last one for a comment after it, since one declaration can become
/// several statements.
struct Heirs<'p, 'a> {
    program: &'p Program<'a>,
    /// Sorted by where the place starts, and in source order at one place.
    lost: Vec<Lost<'p>>,
}

impl<'p> Heirs<'p, '_> {
    /// The comments whose owner started at `start`.
    fn at(&mut self, start: u32) -> impl Iterator<Item = &mut Lost<'p>> {
        let first = self.lost.partition_point(|lost| lost.place.start < start);
        (self.lost[first..].iter_mut()).take_while(move |lost| lost.place.start == start)
    }
}

impl<'a> Visit<'a> for Heirs<'_, 'a> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        // A `"use strict"` the emit adds comes before the comments of the first statement.
        if matches!(kind, AstKind::Program(_) | AstKind::Directive(_)) {
            return;
        }
        let span = kind.span();
        let program = self.program;
        for lost in self.at(span.start) {
            let takes = match lost.comment.placement {
                CommentPlacement::Leading => !lost.found,
                CommentPlacement::Dangling => !lost.found && span == lost.place,
                CommentPlacement::Trailing => lost.inside.is_none() && span == lost.place,
            };
            if !takes {
                continue;
            }
            if kind.node_id() == NodeId::DUMMY {
                kind.set_node_id(program.next_node_id.next_id());
            }
            lost.comment.node_id.set(Some(kind.node_id()));
            lost.inside = Some(kind.node_id());
            lost.found = true;
        }
    }

    fn leave_node(&mut self, kind: AstKind<'a>) {
        for lost in self.at(kind.span().start) {
            if lost.inside == Some(kind.node_id()) {
                lost.inside = None;
            }
        }
    }
}
