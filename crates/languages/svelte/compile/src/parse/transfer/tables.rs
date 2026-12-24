//! The tree as JavaScript reads it, and as its JSON.

use super::{ARRAY, FALSE, INTEGER, KIND, LITERAL, NULL, TRUE, Tables, Transfer, close_array};

impl Transfer {
    /// The tree as the JSON the official parser's tree prints as.
    #[must_use]
    pub fn json(&self) -> String {
        let mut json = String::with_capacity(self.literals.len() + self.tokens.len() * 8);
        if !self.tokens.is_empty() {
            self.print(0, &mut json);
        }
        json
    }

    /// The tree as JavaScript reads it.
    #[must_use]
    pub fn into_tables(self) -> Tables {
        let mut kinds = String::from("[");
        for kind in &self.kind_names {
            kinds.push('"');
            kinds.push_str(kind);
            kinds.push_str("\",");
        }
        close_array(&mut kinds);
        // Measured over the corpus: about 55 bytes for each object's keys.
        let mut keys = String::with_capacity(self.key_starts.len() * 64);
        keys.push('[');
        for object in self.key_starts.windows(2) {
            // Each list as JSON text, inside a JSON string.
            keys.push_str("\"[");
            for (index, key) in self.keys[object[0] as usize..object[1] as usize]
                .iter()
                .enumerate()
            {
                if index > 0 {
                    keys.push(',');
                }
                keys.push_str("\\\"");
                if key.contains(['"', '\\']) {
                    for character in key.chars() {
                        match character {
                            '"' => keys.push_str("\\\\\\\""),
                            '\\' => keys.push_str("\\\\\\\\"),
                            other => keys.push(other),
                        }
                    }
                } else {
                    keys.push_str(key);
                }
                keys.push_str("\\\"");
            }
            keys.push_str("]\",");
        }
        close_array(&mut keys);
        Tables {
            tokens: self.tokens,
            literals: self.literals,
            kinds,
            keys,
        }
    }

    fn literal(&self, index: usize) -> &str {
        let start = self.literal_starts[index] as usize;
        let end = self
            .literal_starts
            .get(index + 1)
            .map_or(self.literals.len() - 1, |&next| next as usize - 1);
        &self.literals[start..end]
    }

    /// Prints the value at `at`, and returns the token after it.
    fn print(&self, at: usize, json: &mut String) -> usize {
        let token = self.tokens[at];
        let number = token >> 3;
        let mut next = at + 1;
        match token & 7 {
            NULL => json.push_str("null"),
            TRUE => json.push_str("true"),
            FALSE => json.push_str("false"),
            INTEGER => json.push_str(itoa::Buffer::new().format(number)),
            LITERAL => json.push_str(self.literal(number as usize)),
            KIND => {
                json.push('"');
                json.push_str(self.kind_names[number as usize]);
                json.push('"');
            }
            ARRAY => {
                json.push('[');
                for index in 0..number {
                    if index > 0 {
                        json.push(',');
                    }
                    next = self.print(next, json);
                }
                json.push(']');
            }
            _ => {
                json.push('{');
                let (start, end) = (
                    self.key_starts[number as usize],
                    self.key_starts[number as usize + 1],
                );
                for (index, key) in self.keys[start as usize..end as usize].iter().enumerate() {
                    if index > 0 {
                        json.push(',');
                    }
                    json.push('"');
                    json.push_str(key);
                    json.push_str("\":");
                    next = self.print(next, json);
                }
                json.push('}');
            }
        }
        next
    }
}
