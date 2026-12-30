//! What the names of the functions and the deriveds wait for, through what their code reads.

use std::collections::VecDeque;

use rustc_hash::{FxHashMap, FxHashSet};

use super::{Blocker, Name};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Node<'a> {
    Name(Name<'a>),
    /// The value of a deferred declaration, which all the names of its pattern share.
    Value(usize),
}

pub(super) struct Dependencies<'a> {
    dependents: FxHashMap<Node<'a>, Vec<Node<'a>>>,
    blockers: FxHashMap<Node<'a>, Blocker>,
    /// What may still get a later blocker: every other node's is final.
    changing: FxHashSet<Node<'a>>,
    pending: VecDeque<Node<'a>>,
    /// What `pending` holds.
    queued: FxHashSet<Node<'a>>,
}

impl<'a> Dependencies<'a> {
    pub(super) fn new(
        blockers: impl IntoIterator<Item = (Name<'a>, Blocker)>,
        changing: impl IntoIterator<Item = Node<'a>>,
    ) -> Self {
        Self {
            dependents: FxHashMap::default(),
            blockers: (blockers.into_iter())
                .map(|(name, blocker)| (Node::Name(name), blocker))
                .collect(),
            changing: changing.into_iter().collect(),
            pending: VecDeque::new(),
            queued: FxHashSet::default(),
        }
    }

    pub(super) fn add(&mut self, node: Node<'a>, dependency: Node<'a>) {
        if node == dependency {
            return;
        }
        if self.changing.contains(&dependency) {
            self.dependents.entry(dependency).or_default().push(node);
            if self.blockers.contains_key(&dependency) {
                self.pend(dependency);
            }
        } else if let Some(&blocker) = self.blockers.get(&dependency) {
            self.wait(node, blocker);
        }
    }

    fn pend(&mut self, node: Node<'a>) {
        if self.queued.insert(node) {
            self.pending.push_back(node);
        }
    }

    /// `node` waits for `blocker` too, which matters when it is later than its own.
    fn wait(&mut self, node: Node<'a>, blocker: Blocker) {
        let own = self.blockers.get(&node);
        if own.is_none_or(|own| own.step < blocker.step) {
            self.blockers.insert(node, blocker);
            self.pend(node);
        }
    }

    /// Blockers only ever get later, so a cycle settles.
    pub(super) fn settle(mut self) -> FxHashMap<Node<'a>, Blocker> {
        while let Some(dependency) = self.pending.pop_front() {
            self.queued.remove(&dependency);
            let blocker = self.blockers[&dependency];
            let Some(dependents) = self.dependents.remove(&dependency) else {
                continue;
            };
            for &node in &dependents {
                self.wait(node, blocker);
            }
            self.dependents.insert(dependency, dependents);
        }
        self.blockers
    }
}
