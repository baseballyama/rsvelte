//! Vendored tables of text that hold no pointers.
//!
//! A `static` that holds a `&str` holds an address, which the loader rewrites at every start of a
//! position-independent program. A table that keeps each text as an offset into one [`Strings`]
//! holds plain integers, so the loader has nothing to rewrite in it.

/// The text every [`Text`] of one table points into.
#[derive(Debug)]
pub struct Strings(&'static str);

/// A text of a [`Strings`], by its byte offset and length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text {
    start: u32,
    len: u32,
}

/// Rows of one table, by the first and their count.
#[derive(Clone, Copy, Debug)]
pub struct Run {
    start: u32,
    len: u32,
}

impl Strings {
    #[must_use]
    pub const fn new(all: &'static str) -> Self {
        Self(all)
    }

    #[must_use]
    pub fn get(&self, text: Text) -> &'static str {
        let all: &'static str = self.0;
        &all[text.range()]
    }

    /// The text's bytes, which order as the text does, without the check of its boundaries.
    #[must_use]
    pub fn bytes(&self, text: Text) -> &'static [u8] {
        let all: &'static [u8] = self.0.as_bytes();
        &all[text.range()]
    }

    /// Whether `text` is `name`; a length that differs answers without reading the text.
    #[must_use]
    pub fn is(&self, text: Text, name: &str) -> bool {
        text.len as usize == name.len() && self.bytes(text) == name.as_bytes()
    }

    /// Whether `text` is `name`, ignoring ASCII case; checks the length first, as [`Self::is`].
    #[must_use]
    pub fn is_ignoring_ascii_case(&self, text: Text, name: &str) -> bool {
        text.len as usize == name.len() && self.bytes(text).eq_ignore_ascii_case(name.as_bytes())
    }

    /// Each of `texts`, in order.
    pub fn iter(
        &self,
        texts: &'static [Text],
    ) -> impl ExactSizeIterator<Item = &'static str> + Clone {
        let all: &'static str = self.0;
        texts.iter().map(move |text| &all[text.range()])
    }

    /// Each row of `rows`, both of its texts read.
    pub fn pairs(
        &self,
        rows: &'static [(Text, Text)],
    ) -> impl ExactSizeIterator<Item = (&'static str, &'static str)> + Clone {
        let all: &'static str = self.0;
        (rows.iter()).map(move |&(key, value)| (&all[key.range()], &all[value.range()]))
    }

    /// Whether one of `texts` is `name`.
    #[must_use]
    pub fn contains(&self, texts: &[Text], name: &str) -> bool {
        texts.iter().any(|&text| self.is(text, name))
    }

    /// Where `name` is among `rows`, which `key` sorts by their text's bytes, as
    /// [`slice::binary_search_by`] answers.
    ///
    /// # Errors
    ///
    /// Where `name` would go when no row is `name`.
    pub fn search<T>(
        &self,
        rows: &[T],
        name: &str,
        key: impl Fn(&T) -> Text,
    ) -> Result<usize, usize> {
        rows.binary_search_by(|row| self.bytes(key(row)).cmp(name.as_bytes()))
    }
}

impl Text {
    #[must_use]
    pub const fn new(start: u32, len: u32) -> Self {
        Self { start, len }
    }

    const fn range(self) -> std::ops::Range<usize> {
        self.start as usize..self.start as usize + self.len as usize
    }
}

impl Run {
    pub const EMPTY: Self = Self::new(0, 0);

    #[must_use]
    pub const fn new(start: u32, len: u32) -> Self {
        Self { start, len }
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.len == 0
    }

    /// Its rows of `table`.
    #[must_use]
    pub fn of<T>(self, table: &'static [T]) -> &'static [T] {
        &table[self.start as usize..self.start as usize + self.len as usize]
    }
}

#[cfg(test)]
mod tests;
