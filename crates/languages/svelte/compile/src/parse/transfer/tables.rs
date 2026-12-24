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
        let mut keys = String::with_capacity(self.objects.len() * 64);
        keys.push('[');
        for object in &self.objects {
            keys.push_str(&object.json);
            keys.push(',');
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
                for (index, key) in self.objects[number as usize].keys.iter().enumerate() {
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
