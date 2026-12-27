//! The tab stops in an expansion, such as `${1}` and `${2:name}`.

use std::ops::Range;

/// A tab stop: where it is written, its number and its name, or an empty one.
#[derive(Debug)]
pub struct Stop<'a> {
    pub range: Range<usize>,
    pub number: &'a str,
    pub name: &'a str,
}

/// Each tab stop of `text` in order.
pub fn stops(text: &str) -> impl Iterator<Item = Stop<'_>> {
    let mut from = 0;
    std::iter::from_fn(move || {
        while let Some(found) = text[from..].find("${") {
            let start = from + found;
            let inner = start + 2;
            from = inner;
            let digits = (text.as_bytes()[inner..].iter())
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            let after = inner + digits;
            let Some(length) = length_to_end(&text[after..]) else {
                continue;
            };
            let name = &text[after..after + length];
            let escaped = text[..start].ends_with('\\');
            if digits == 0 || escaped || !(name.is_empty() || name.starts_with(':')) {
                continue;
            }
            from = after + length + 1;
            return Some(Stop {
                range: start..from,
                number: &text[inner..after],
                name: name.strip_prefix(':').unwrap_or_default(),
            });
        }
        None
    })
}

/// How long `text` is up to the `}` that no `{` in it opens.
fn length_to_end(text: &str) -> Option<usize> {
    let mut open = 0_usize;
    text.bytes().position(|byte| {
        match byte {
            b'{' => open += 1,
            b'}' if open == 0 => return true,
            b'}' => open -= 1,
            _ => {}
        }
        false
    })
}

/// `text` with its last tab stop as `${0}`, where the editor ends, unless it has a name.
#[must_use]
pub fn with_last(text: &str) -> String {
    let mut last: Option<(u32, bool)> = None;
    for stop in stops(text) {
        let number = stop.number.parse().unwrap_or(u32::MAX);
        // A name may hold a tab stop of its own.
        if number == 0 || stop.name.contains("${0") {
            return text.to_owned();
        }
        if last.is_none_or(|(largest, _)| number > largest) {
            last = Some((number, stop.name.is_empty()));
        }
    }
    let Some((last, true)) = last else {
        return text.to_owned();
    };
    replaced(text, |stop| {
        (stop.number.parse() == Ok(last)).then(|| match stop.name {
            "" => "${0}".to_owned(),
            name => format!("${{0:{name}}}"),
        })
    })
}

/// `text` as it looks once it is in: a tab stop as its name, or as `|` where it has none.
#[must_use]
pub fn shown(text: &str) -> String {
    replaced(text, |stop| {
        Some(match stop.name {
            "" => "|".to_owned(),
            name => shown(name),
        })
    })
}

/// `text` without its tab stops, but with their names.
#[must_use]
pub fn removed(text: &str) -> String {
    replaced(text, |stop| Some(removed(stop.name)))
}

/// `text` with each `$` that starts no tab stop escaped, so that an editor writes it.
#[must_use]
pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        if c == '$' && !text[at + 1..].starts_with('{') && !text[..at].ends_with('\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `text` with what `write` gives in place of each tab stop, where it gives something.
fn replaced(text: &str, write: impl Fn(&Stop<'_>) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for stop in stops(text) {
        if let Some(new) = write(&stop) {
            out.push_str(&text[from..stop.range.start]);
            out.push_str(&new);
            from = stop.range.end;
        }
    }
    out.push_str(&text[from..]);
    out
}
