//! The source map `magic-string` writes for the edits of a development stylesheet, which Svelte
//! appends to a stylesheet it injects.

use std::fmt::Write as _;

use rsvelte_kernel::source::positions::Span;

/// `magic-string`'s `Mappings`: segments of 0-based lines and UTF-16 columns.
struct Mappings {
    lines: Vec<Vec<[u32; 3]>>,
    column: u32,
}

impl Mappings {
    fn new() -> Self {
        Self {
            lines: vec![Vec::new()],
            column: 0,
        }
    }

    fn segment(&mut self, (line, column): (u32, u32)) {
        let generated = self.column;
        self.lines
            .last_mut()
            .expect("a line")
            .push([generated, line, column]);
    }

    fn newline(&mut self) {
        self.lines.push(Vec::new());
        self.column = 0;
    }

    fn advance(&mut self, text: &str) {
        let mut lines = text.split('\n');
        let mut last = lines.next().unwrap_or_default();
        for line in lines {
            self.newline();
            last = line;
        }
        self.column += utf16(last);
    }

    /// `addEdit`: a segment at the start of each line of `content`, all at `at`.
    fn edit(&mut self, content: &str, at: (u32, u32)) {
        if content.is_empty() {
            return;
        }
        let mut rest = content;
        while let Some(newline) = rest.find('\n')
            && newline + 1 < rest.len()
        {
            self.segment(at);
            self.newline();
            rest = &rest[newline + 1..];
        }
        self.segment(at);
        self.advance(rest);
    }

    /// `addUneditedChunk`: a segment at the start of the chunk and of each of its lines, and at
    /// each location the walk marked.
    fn unedited(&mut self, source: &str, chunk: Span, mut at: (u32, u32), locations: &[u32]) {
        let mut first = true;
        let text = &source[chunk.start_offset as usize..chunk.end_offset as usize];
        for (offset, c) in text.char_indices() {
            if c == '\n' {
                at = (at.0 + 1, 0);
                self.newline();
                first = true;
                continue;
            }
            let offset = chunk.start_offset + offset as u32;
            if first || locations.binary_search(&offset).is_ok() {
                self.segment(at);
            }
            let units = c.len_utf16() as u32;
            at.1 += units;
            self.column += units;
            first = false;
        }
    }

    fn encode(&self) -> String {
        let mut out = String::new();
        let (mut line, mut column) = (0_i64, 0_i64);
        for (i, segments) in self.lines.iter().enumerate() {
            if i > 0 {
                out.push(';');
            }
            let mut generated = 0_i64;
            for (j, &[g, l, c]) in segments.iter().enumerate() {
                if j > 0 {
                    out.push(',');
                }
                vlq(&mut out, i64::from(g) - generated);
                vlq(&mut out, 0);
                vlq(&mut out, i64::from(l) - line);
                vlq(&mut out, i64::from(c) - column);
                generated = i64::from(g);
                (line, column) = (i64::from(l), i64::from(c));
            }
        }
        out
    }
}

/// The source map of the stylesheet that `edits` make of `range` of `source`, with `locations`
/// sorted: `magic-string`'s `generateMap({ includeContent: true, source: filename, file: filename
/// })` as JSON.
pub(super) fn json(
    source: &str,
    filename: &str,
    edits: &[(u32, u32, &str)],
    range: Span,
    locations: &[u32],
) -> String {
    let starts: Vec<u32> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(i, _)| i as u32 + 1))
        .collect();
    let locate = |offset: u32| {
        let line = starts.partition_point(|&start| start <= offset) - 1;
        let start = starts[line] as usize;
        (line as u32, utf16(&source[start..offset as usize]))
    };
    let mut mappings = Mappings::new();
    let mut position = range.start_offset;
    for &(start, end, text) in edits {
        if position < start {
            let chunk = Span::new(position, start);
            mappings.unedited(source, chunk, locate(position), locations);
        }
        if start == end {
            mappings.advance(text);
        } else {
            mappings.edit(text, locate(start));
        }
        position = end;
    }
    if position < range.end_offset {
        let chunk = Span::new(position, range.end_offset);
        mappings.unedited(source, chunk, locate(position), locations);
    }
    let name = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let mut json = String::from("{\"version\":3,\"file\":");
    json_string(&mut json, name);
    json.push_str(",\"sources\":[");
    json_string(&mut json, name);
    json.push_str("],\"sourcesContent\":[");
    json_string(&mut json, source);
    json.push_str("],\"names\":[],\"mappings\":\"");
    json.push_str(&mappings.encode());
    json.push_str("\"}");
    json
}

/// `SourceMap.toUrl()`.
pub(super) fn url(json: &str) -> String {
    format!(
        "data:application/json;charset=utf-8;base64,{}",
        base64(json.as_bytes())
    )
}

fn utf16(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

/// `JSON.stringify` of a string.
fn json_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                write!(out, "\\u{:04x}", u32::from(c)).expect("a String takes any write");
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn vlq(out: &mut String, value: i64) {
    let mut v = (value.unsigned_abs() << 1) | u64::from(value < 0);
    loop {
        let mut digit = (v & 31) as u8;
        v >>= 5;
        if v > 0 {
            digit |= 32;
        }
        out.push(BASE64[digit as usize] as char);
        if v == 0 {
            break;
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
