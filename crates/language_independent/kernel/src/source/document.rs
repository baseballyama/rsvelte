//! A document: the text every task of a run reads, and the one place its size is checked.

use std::path::{Path, PathBuf};

use crate::source::positions::MAXIMUM_SOURCE_LENGTH;

/// Built only by [`Document::new`], which checks the size limit.
#[non_exhaustive]
#[derive(Debug)]
pub struct Document {
    /// Path as the user knows it; also the `filename` that output may depend on. A task that
    /// reads the files around the document names it by [`Document::file_path`] instead.
    pub path: String,
    pub text: String,
    /// The file the host read the text from; `None` when the document has a name only, such as a
    /// corpus unit or an editor buffer, so no task looks for files next to it. It names the same
    /// file as `path`, perhaps spelled another way.
    pub file: Option<PathBuf>,
    /// Whether `text` is what the disk holds in `file`, so a program that reads the file, such as
    /// a type checker, reads the same text.
    pub on_disk: bool,
    /// The name the caller gave, when the output names the document by another `path`, such as
    /// one below a root directory.
    pub given: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DocumentError {
    /// Byte length; positions are `u32` (see `MAXIMUM_SOURCE_LENGTH`).
    TooLarge(usize),
}

impl Document {
    /// # Errors
    ///
    /// [`DocumentError::TooLarge`] if `text` is `MAXIMUM_SOURCE_LENGTH` bytes or longer.
    pub fn new(path: impl Into<String>, text: impl Into<String>) -> Result<Self, DocumentError> {
        let text = text.into();
        if text.len() >= MAXIMUM_SOURCE_LENGTH as usize {
            return Err(DocumentError::TooLarge(text.len()));
        }
        Ok(Self {
            path: path.into(),
            text,
            file: None,
            on_disk: false,
            given: None,
        })
    }

    /// The document that the caller named `given`, which the output names by `path`.
    #[must_use]
    pub fn given_as(mut self, given: String) -> Self {
        self.given = Some(given);
        self
    }

    /// The name the caller gave, else the path.
    #[must_use]
    pub fn given_name(&self) -> &str {
        self.given.as_deref().unwrap_or(&self.path)
    }

    /// The document as read from `file`.
    #[must_use]
    pub fn read_from(mut self, file: PathBuf) -> Self {
        self.file = Some(file);
        self
    }

    /// The document as read from `file`, whose text is what the disk holds there.
    #[must_use]
    pub fn read_from_disk(self, file: PathBuf) -> Self {
        Self {
            on_disk: true,
            ..self.read_from(file)
        }
    }

    /// The file the text was read from, else the path: what a tool that reads the files around
    /// the document, such as a type checker, knows it by.
    #[must_use]
    pub fn file_path(&self) -> &Path {
        self.file
            .as_deref()
            .unwrap_or_else(|| Path::new(&self.path))
    }
}
