use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_typescript_tree::Tree;

/// A component the parser rejects: its error, and the trees of the parts it read.
///
/// Acorn throws an error in a part, such as `delete x`, as it reads it, before the parser goes on
/// to the error here; oxc finds it after the parser, in these trees.
#[derive(Clone, Debug)]
pub struct ParseError {
    pub(super) error: Diagnostic,
    pub(super) read: Tree,
    pub(super) raised_at: u32,
}

impl ParseError {
    /// The trees of the parts the parser read.
    #[must_use]
    pub const fn read(&self) -> &Tree {
        &self.read
    }

    /// How far the parser had read when it raised the error: where it stopped, or the style
    /// element whose sheet failed, which it raises as it reads that element.
    #[must_use]
    pub const fn raised_at(&self) -> u32 {
        self.raised_at
    }
}

impl std::ops::Deref for ParseError {
    type Target = Diagnostic;

    fn deref(&self) -> &Diagnostic {
        &self.error
    }
}

impl From<ParseError> for Diagnostic {
    fn from(error: ParseError) -> Self {
        error.error
    }
}

impl<'a> From<&'a ParseError> for &'a Diagnostic {
    fn from(error: &'a ParseError) -> Self {
        &error.error
    }
}
