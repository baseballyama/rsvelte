//! An error that stops a compile, with how far the official compiler had got when it raised it:
//! that decides which of the `runes` and `css` functions it asked, and how it named the file.

use rsvelte_kernel::diagnostics::Diagnostic;

/// How far the official compiler had got when it raised an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reached {
    /// Parsing the source, erasing its types or building its scopes, before it asks the `runes`
    /// function.
    Scopes,
    /// Checking the `$` names, once it has asked `runes` and before it asks `css`.
    Names,
    /// Checking the options against the renderer, once it has asked every function but `cssHash`.
    Options,
    /// The analysis, once it has dropped `rootDir` from the filename.
    Analysis,
}

#[derive(Clone, Debug)]
pub(crate) struct Rejection {
    pub(crate) reached: Reached,
    pub(crate) diagnostic: Diagnostic,
}

impl Rejection {
    pub(crate) const fn at(reached: Reached, diagnostic: Diagnostic) -> Self {
        Self {
            reached,
            diagnostic,
        }
    }

    /// An error of the parse, the erasure of the types or the scopes.
    pub(crate) const fn parsing(diagnostic: Diagnostic) -> Self {
        Self::at(Reached::Scopes, diagnostic)
    }
}

/// An error the analysis or a later step raises.
impl From<Diagnostic> for Rejection {
    fn from(diagnostic: Diagnostic) -> Self {
        Self::at(Reached::Analysis, diagnostic)
    }
}
