//! Finds the abbreviation typed before the cursor.

use std::ops::Range;

/// How many bytes an abbreviation has at most: telling a tag from an abbreviation reads all of it
/// at each `>`.
const LONGEST: usize = 2000;

/// The abbreviation of `line` that ends at `offset`, or after the brackets an editor closed by
/// itself there.
pub(crate) fn abbreviation(line: &str, offset: usize) -> Option<Range<usize>> {
    let bytes = line.as_bytes();
    let mut end = offset;
    if matches!(bytes.get(end), Some(b'"' | b'\'')) {
        end += 1;
    }
    while matches!(bytes.get(end), Some(b')' | b']' | b'}')) {
        end += 1;
    }
    let mut reader = Reader {
        bytes,
        first: end.saturating_sub(LONGEST),
        at: end,
    };
    // Each closing bracket read, whose opening one comes further back.
    let mut open: Vec<u8> = Vec::new();
    let mut in_attributes = 0_usize;
    while let Some(byte) = reader.peek() {
        let in_text = open.last() == Some(&b'}');
        match byte {
            b'}' => open.push(byte),
            b'{' if in_text => {
                open.pop();
            }
            _ if in_text => {}
            b')' | b']' => {
                in_attributes += usize::from(byte == b']');
                open.push(byte);
            }
            b'(' | b'[' | b'{' => {
                if open.last() != Some(&closing(byte)) {
                    break;
                }
                open.pop();
                in_attributes -= usize::from(byte == b'[');
            }
            _ if in_attributes > 0 => {}
            _ => {
                if reader.ends_tag() || !is_abbreviation(byte) {
                    break;
                }
            }
        }
        reader.at -= 1;
    }
    if !open.is_empty() || (reader.at == reader.first && reader.first > 0) {
        return None;
    }
    // An abbreviation starts with no operator but `.` or `#`.
    let operators = (bytes[reader.at..end].iter())
        .take_while(|byte| matches!(byte, b'*' | b'+' | b'>' | b'^'))
        .count();
    let start = reader.at + operators;
    (start < end).then_some(start..end)
}

/// Reads bytes from the end of a line towards its start.
struct Reader<'a> {
    bytes: &'a [u8],
    /// Where it stops.
    first: usize,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        (self.at > self.first).then(|| self.bytes[self.at - 1])
    }

    fn eat(&mut self, wanted: impl Fn(u8) -> bool) -> bool {
        let found = self.peek().is_some_and(wanted);
        self.at -= usize::from(found);
        found
    }

    fn eat_while(&mut self, wanted: impl Fn(u8) -> bool) -> bool {
        let start = self.at;
        while self.eat(&wanted) {}
        self.at < start
    }

    /// Whether what is before here ends with the tag of an element.
    fn ends_tag(&self) -> bool {
        let mut reader = Reader { ..*self };
        if !reader.eat(|byte| byte == b'>') {
            return false;
        }
        reader.eat(|byte| byte == b'/');
        while reader.at > reader.first {
            reader.eat_while(is_blank);
            if !reader.eat_while(is_name) {
                if reader.quoted_attribute() || reader.unquoted_attribute() {
                    continue;
                }
                return false;
            }
            if reader.eat(|byte| byte == b'/') {
                return reader.eat(|byte| byte == b'<');
            }
            if reader.eat(|byte| byte == b'<') {
                return true;
            }
            if reader.eat(is_blank) {
                continue;
            }
            if reader.eat(|byte| byte == b'=') {
                if reader.eat_while(is_name) {
                    continue;
                }
                return false;
            }
            return reader.unquoted_attribute();
        }
        false
    }

    fn quoted_attribute(&mut self) -> bool {
        let start = self.at;
        if let Some(quote @ (b'"' | b'\'')) = self.peek() {
            self.at -= 1;
            while let Some(byte) = self.peek() {
                self.at -= 1;
                if byte == quote && self.peek() != Some(b'\\') {
                    if self.eat(|byte| byte == b'=') && self.eat_while(is_name) {
                        return true;
                    }
                    break;
                }
            }
        }
        self.at = start;
        false
    }

    fn unquoted_attribute(&mut self) -> bool {
        let start = self.at;
        let mut open: Vec<u8> = Vec::new();
        while let Some(byte) = self.peek() {
            match byte {
                b')' | b']' | b'}' => open.push(byte),
                b'(' | b'[' | b'{' => {
                    if open.pop() != Some(closing(byte)) {
                        break;
                    }
                }
                b'=' | b' ' | b'\t' | b'"' | b'\'' => break,
                _ => {}
            }
            self.at -= 1;
        }
        if self.at < start && self.eat(|byte| byte == b'=') && self.eat_while(is_name) {
            return true;
        }
        self.at = start;
        false
    }
}

/// The bracket that closes `open`.
const fn closing(open: u8) -> u8 {
    match open {
        b'(' => b')',
        b'[' => b']',
        _ => b'}',
    }
}

const fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

const fn is_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'-')
}

fn is_abbreviation(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"#.*:$-_!@%^+>/".contains(&byte)
}
