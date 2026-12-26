//! The names a start tag has given, to find one given twice.

use rustc_hash::FxHashSet;

use super::Unique;

/// Names a tag keeps in place before it moves them to a hash set: most tags have a few.
const INLINE: usize = 8;

type Name<'a> = (Unique, &'a str);

/// Upstream's `unique_names` for one start tag.
#[derive(Default)]
pub(in crate::parse) struct UniqueNames<'a> {
    inline: [Option<Name<'a>>; INLINE],
    len: usize,
    /// Every name once the tag has more than [`INLINE`]; empty until then.
    spilled: FxHashSet<Name<'a>>,
}

impl<'a> UniqueNames<'a> {
    pub(in crate::parse) fn clear(&mut self) {
        self.len = 0;
        self.spilled.clear();
    }

    pub(in crate::parse) fn contains(&self, name: Name<'a>) -> bool {
        if self.spilled.is_empty() {
            self.inline[..self.len].contains(&Some(name))
        } else {
            self.spilled.contains(&name)
        }
    }

    pub(in crate::parse) fn insert(&mut self, name: Name<'a>) {
        if self.spilled.is_empty() {
            if let Some(slot) = self.inline.get_mut(self.len) {
                *slot = Some(name);
                self.len += 1;
                return;
            }
            self.spilled.extend(self.inline.iter().flatten());
        }
        self.spilled.insert(name);
    }
}

#[cfg(test)]
mod tests;
