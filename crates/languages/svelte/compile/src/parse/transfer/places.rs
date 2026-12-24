/// How many constants [`Places`] holds.
const PLACES: usize = 128;

/// The indexes of constants by where their text is, one slot each: a hit hashes no text, and a
/// miss allocates nothing, so what a tree allocates never depends on where the linker put them.
pub(super) struct Places([(usize, usize, u32); PLACES]);

impl Places {
    pub(super) const fn new() -> Self {
        Self([(0, 0, 0); PLACES])
    }

    fn slot(text: &'static str) -> usize {
        (text.as_ptr() as usize >> 3) % PLACES
    }

    pub(super) fn get(&self, text: &'static str) -> Option<u32> {
        let (at, length, index) = self.0[Self::slot(text)];
        (at == text.as_ptr() as usize && length == text.len()).then_some(index)
    }

    pub(super) fn set(&mut self, text: &'static str, index: u32) {
        self.0[Self::slot(text)] = (text.as_ptr() as usize, text.len(), index);
    }
}
