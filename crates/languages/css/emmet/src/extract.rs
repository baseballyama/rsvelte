//! Finds the abbreviation typed before the cursor.

use std::ops::Range;

/// How many bytes an abbreviation has at most.
const LONGEST: usize = 500;

/// The abbreviation of `line` that ends at `end`.
pub(crate) fn abbreviation(line: &str, end: usize) -> Option<Range<usize>> {
    let mut open = 0_usize;
    let mut start = end;
    for byte in line.as_bytes()[..end].iter().rev() {
        match byte {
            b')' => open += 1,
            b'(' if open == 0 => break,
            b'(' => open -= 1,
            _ if is_abbreviation(*byte) => {}
            _ => break,
        }
        start -= 1;
    }
    let operators = line.as_bytes()[start..end]
        .iter()
        .take_while(|byte| matches!(byte, b'*' | b'+' | b'>' | b'^'));
    start += operators.count();
    (open == 0 && start < end && end - start <= LONGEST).then_some(start..end)
}

fn is_abbreviation(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"#.*:$-_!@%^+>/".contains(&byte)
}
