/// The values of constants by where their text is and a number they go with, one slot each: a
/// hit hashes no text, and a miss allocates nothing, so what a tree allocates never depends on
/// where the linker put them.
pub(super) struct Places<const SLOTS: usize>(Box<[(u32, usize, usize, u32)]>);

impl<const SLOTS: usize> Places<SLOTS> {
    pub(super) fn new() -> Self {
        const { assert!(SLOTS.is_power_of_two(), "a slot is the low bits of a hash") };
        Self(vec![(0, 0, 0, 0); SLOTS].into_boxed_slice())
    }

    fn slot(with: u32, text: &'static str) -> usize {
        ((text.as_ptr() as usize >> 3) ^ (with as usize).wrapping_mul(0x9E37_79B9)) & (SLOTS - 1)
    }

    pub(super) fn get(&self, with: u32, text: &'static str) -> Option<u32> {
        let (number, at, length, value) = self.0[Self::slot(with, text)];
        (number == with && at == text.as_ptr() as usize && length == text.len()).then_some(value)
    }

    pub(super) fn set(&mut self, with: u32, text: &'static str, value: u32) {
        self.0[Self::slot(with, text)] = (with, text.as_ptr() as usize, text.len(), value);
    }
}
