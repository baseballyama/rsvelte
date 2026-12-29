//! The names the official compiler gives a source: the `filename` option as written, which its
//! component's name comes from, and `state.filename`, which the hashes and the diagnostics read.

use std::borrow::Cow;

use crate::UNKNOWN_FILENAME;

/// A source's `filename` and `rootDir` options.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Filename<'a> {
    pub(crate) written: &'a str,
    root_dir: Option<&'a str>,
}

impl<'a> Filename<'a> {
    pub(crate) const fn new(written: &'a str, root_dir: Option<&'a str>) -> Self {
        Self { written, root_dir }
    }

    /// `state.filename` once the official compiler has parsed the source: with forward slashes,
    /// and below `rootDir` when it starts with it.
    pub(crate) fn relative(self) -> Cow<'a, str> {
        let path = forward(self.written);
        let Some(root) = self.root_dir.map(forward) else {
            return path;
        };
        let Some(rest) = path.strip_prefix(&*root) else {
            return path;
        };
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        Cow::Owned(rest.to_owned())
    }

    /// The `filename` of a diagnostic: `state.filename`, which the official compiler shortens by
    /// `rootDir` only once it has parsed the source and checked its names. `None` for a source
    /// without a name.
    pub(crate) fn reported(self, adjusted: bool) -> Option<Cow<'a, str>> {
        (self.written != UNKNOWN_FILENAME).then(|| {
            if adjusted {
                self.relative()
            } else {
                forward(self.written)
            }
        })
    }
}

fn forward(path: &str) -> Cow<'_, str> {
    if path.contains('\\') {
        Cow::Owned(path.replace('\\', "/"))
    } else {
        Cow::Borrowed(path)
    }
}

#[cfg(test)]
mod tests;
