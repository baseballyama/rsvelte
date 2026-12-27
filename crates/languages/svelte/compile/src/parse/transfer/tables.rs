//! The tree as JavaScript reads it, and as its JSON.

use rsvelte_kernel::performance::stack::grow;

use super::shapes::Keys;
use super::{ARRAY, FALSE, INTEGER, KIND, LITERAL, NULL, TRUE, Tables, Transfer, close_array};

impl Transfer {
    /// The tree as the JSON the official parser's tree prints as.
    #[must_use]
    pub fn json(&self) -> String {
        let mut json = String::with_capacity(self.literals.len() + self.tokens.len() * 8);
        if !self.tokens.is_empty() {
            self.print(0, &self.objects.keys(), &mut json);
        }
        json
    }

    /// The tree as JavaScript reads it, for a reader that holds the keys of the first `known`
    /// object indexes of `epoch`.
    #[must_use]
    pub fn into_tables(self, epoch: u32, known: u32) -> Tables {
        let mut kinds = String::from("[");
        for kind in &self.kind_names {
            kinds.push('"');
            kinds.push_str(kind);
            kinds.push_str("\",");
        }
        close_array(&mut kinds);
        let objects = self.objects.keys();
        let first = if epoch == self.objects.epoch && known as usize <= objects.len() {
            known
        } else {
            0
        };
        let mut keys = String::from("[");
        for object in &objects[first as usize..] {
            keys.push_str(&object.json);
            keys.push(',');
        }
        close_array(&mut keys);
        drop(objects);
        Tables {
            tokens: self.tokens,
            literals: self.literals,
            kinds,
            epoch: self.objects.epoch,
            first,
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
    fn print(&self, at: usize, objects: &[Keys], json: &mut String) -> usize {
        let token = self.tokens[at];
        let number = token >> 3;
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
            // A tree nests as deeply as its source.
            _ => return grow(|| self.print_nested(at, objects, json)),
        }
        at + 1
    }

    /// Prints the array or object at `at`, and returns the token after it.
    fn print_nested(&self, at: usize, objects: &[Keys], json: &mut String) -> usize {
        let token = self.tokens[at];
        let number = token >> 3;
        let mut next = at + 1;
        if token & 7 == ARRAY {
            json.push('[');
            for index in 0..number {
                if index > 0 {
                    json.push(',');
                }
                next = self.print(next, objects, json);
            }
            json.push(']');
        } else {
            json.push('{');
            for (index, key) in objects[number as usize].keys.iter().enumerate() {
                if index > 0 {
                    json.push(',');
                }
                json.push('"');
                json.push_str(key);
                json.push_str("\":");
                next = self.print(next, objects, json);
            }
            json.push('}');
        }
        next
    }
}
