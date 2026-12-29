//! Hands the comments of the nodes an emit replaced to what stands in their place.

use oxc_ast::ast::{CommentPlacement, Program};
use oxc_ast::{AstKind, Comment};
use oxc_ast_visit::Visit;
use oxc_span::{GetSpan, Span};
use oxc_syntax::node::NodeId;
use rustc_hash::{FxHashMap, FxHashSet};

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
        let mut spans = Spans {
            owned: owners(&program.comments).collect(),
            spans: FxHashMap::default(),
        };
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
        let mut kept = Spans {
            owned: owners(&program.comments).collect(),
            spans: FxHashMap::default(),
        };
        kept.visit_program(program);
        let mut heirs = Heirs {
            program,
            lost: FxHashMap::default(),
        };
        for (comment, place) in program.comments.iter().zip(self.spans) {
            let is_kept = (comment.node_id.get()).is_some_and(|id| kept.spans.contains_key(&id));
            if let Some(place) = place.filter(|_| !is_kept) {
                heirs.add(comment, place);
            }
        }
        if heirs.lost.is_empty() {
            return;
        }
        heirs.visit_program(program);
        let Some(first) = program.body.first() else {
            return;
        };
        let lost = std::mem::take(&mut heirs.lost);
        for lost in lost.into_values().flatten() {
            if !lost.found && self.header.contains(&lost.comment.span) {
                heirs.add(lost.comment, first.span());
            }
        }
        heirs.visit_statement(first);
    }
}

fn owners(comments: &[Comment]) -> impl Iterator<Item = NodeId> {
    comments.iter().filter_map(|comment| comment.node_id.get())
}

/// The spans of the nodes that own a comment.
struct Spans {
    owned: FxHashSet<NodeId>,
    spans: FxHashMap<NodeId, Span>,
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

/// Finds the outermost node at each lost owner's place: the first one for a comment before the
/// owner or inside it, and the last one for a comment after it, since one declaration can become
/// several statements.
struct Heirs<'p, 'a> {
    program: &'p Program<'a>,
    /// By where the place starts.
    lost: FxHashMap<u32, Vec<Lost<'p>>>,
}

impl<'p> Heirs<'p, '_> {
    fn add(&mut self, comment: &'p Comment, place: Span) {
        self.lost.entry(place.start).or_default().push(Lost {
            comment,
            place,
            inside: None,
            found: false,
        });
    }
}

impl<'a> Visit<'a> for Heirs<'_, 'a> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        // A `"use strict"` the emit adds comes before the comments of the first statement.
        if matches!(kind, AstKind::Program(_) | AstKind::Directive(_)) {
            return;
        }
        let span = kind.span();
        for lost in self.lost.get_mut(&span.start).into_iter().flatten() {
            let takes = match lost.comment.placement {
                CommentPlacement::Leading => !lost.found,
                CommentPlacement::Dangling => !lost.found && span == lost.place,
                CommentPlacement::Trailing => lost.inside.is_none() && span == lost.place,
            };
            if !takes {
                continue;
            }
            if kind.node_id() == NodeId::DUMMY {
                kind.set_node_id(self.program.next_node_id.next_id());
            }
            lost.comment.node_id.set(Some(kind.node_id()));
            lost.inside = Some(kind.node_id());
            lost.found = true;
        }
    }

    fn leave_node(&mut self, kind: AstKind<'a>) {
        for lost in (self.lost.get_mut(&kind.span().start).into_iter()).flatten() {
            if lost.inside == Some(kind.node_id()) {
                lost.inside = None;
            }
        }
    }
}
