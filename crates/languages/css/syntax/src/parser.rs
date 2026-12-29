//! A tolerant subset parser: style rules with selector lists, declarations and at-rules with
//! either a block of rules or a block of declarations. Anything else is a [`ParseError`].

use rsvelte_kernel::index::TypedIndex;
use rsvelte_kernel::source::characters::is_ecmascript_whitespace;
use rsvelte_kernel::source::interning::{Atom, Interner};
use rsvelte_kernel::source::positions::Span;
use rustc_hash::FxHashMap;

use crate::postcss::Dialect;
use crate::syntax_tree::{ComplexSelector, Rule, RuleIdentifier, RuleKind, StyleSheet};

#[derive(Debug, Clone)]
pub struct ParseError {
    /// Svelte's error code.
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

mod declarations;
mod selectors;
mod tokens;

pub use selectors::nth_of_selectors;

type R<T> = Result<T, ParseError>;

/// Parses `content` (a range of `source_text`) as a style sheet.
///
/// # Errors
///
/// [`ParseError`] at the first syntax error: an unterminated comment, a missing brace, or a
/// malformed selector or declaration.
pub fn parse(source_text: &str, content: Span) -> R<StyleSheet> {
    read(
        source_text,
        content.start_offset as usize,
        content.end_offset as usize,
        None,
        None,
    )
}

/// Parses a sheet that Svelte rejects as far as `PostCSS` reads its rules, for linters.
///
/// It skips each declaration to its `;` or `}` outside brackets and strings, and a block without
/// a selector. In [`Dialect::Scss`], it also skips `// …` comments and `#{…}`.
///
/// # Errors
///
/// [`ParseError`] at the first error in a selector or a brace.
pub fn parse_for_lint(source_text: &str, content: Span, dialect: Dialect) -> R<StyleSheet> {
    read(
        source_text,
        content.start_offset as usize,
        content.end_offset as usize,
        None,
        Some(dialect),
    )
}

/// Parses the style sheet that starts at `start` and ends before the first `close` between its
/// rules, or at the end of `source_text`.
///
/// It reads the sheet of an element that ends where its sheet does, so a `close` inside a string,
/// a `url()` or a comment is the sheet's.
///
/// # Errors
///
/// [`ParseError`] at the first syntax error, as [`parse`] returns it.
pub fn parse_until(source_text: &str, start: u32, close: &str) -> R<StyleSheet> {
    read(
        source_text,
        start as usize,
        source_text.len(),
        Some(close.as_bytes()),
        None,
    )
}

fn read(
    source_text: &str,
    start: usize,
    end: usize,
    close: Option<&[u8]>,
    lint: Option<Dialect>,
) -> R<StyleSheet> {
    let mut p = Parser::new(source_text, start, end, close, lint);
    let rules = p.rules(false)?;
    Ok(StyleSheet {
        content: Span::new(start as u32, p.position as u32),
        rules: rules.into_boxed_slice(),
        comments: p.comments,
        whitespace: p.whitespace.into_boxed_slice(),
        comment_closers: p.comment_closers,
        selector_count: p.selector_count,
        relative_count: p.relative_count,
        value_tokens: p.value_tokens,
        rule_count: p.rule_count,
        atoms: p.atoms,
        escaped: p.escaped,
    })
}

impl<'a> Parser<'a> {
    fn new(
        source_text: &'a str,
        start: usize,
        end: usize,
        close: Option<&'a [u8]>,
        lint: Option<Dialect>,
    ) -> Self {
        Parser {
            tolerant: lint.is_some(),
            scss: lint == Some(Dialect::Scss),
            b: source_text.as_bytes(),
            source_text,
            position: start,
            end,
            close,
            comments: Vec::new(),
            whitespace: Vec::new(),
            comment_closers: Vec::new(),
            selector_count: 0,
            relative_count: 0,
            value_tokens: Vec::new(),
            rule_count: 0,
            current_rule: None,
            selector_parent: None,
            atoms: Interner::new(),
            escaped: FxHashMap::default(),
        }
    }
}

struct Parser<'a> {
    /// [`parse_for_lint`]'s reading.
    tolerant: bool,
    scss: bool,
    b: &'a [u8],
    source_text: &'a str,
    position: usize,
    end: usize,
    close: Option<&'a [u8]>,
    comments: Vec<Span>,
    whitespace: Vec<Span>,
    comment_closers: Vec<Span>,
    selector_count: u32,
    relative_count: u32,
    value_tokens: Vec<Span>,
    rule_count: usize,
    current_rule: Option<RuleIdentifier>,
    selector_parent: Option<RuleIdentifier>,
    atoms: Interner,
    escaped: FxHashMap<Span, Atom>,
}

impl Parser<'_> {
    /// The error of Svelte's `eat(token, true)`.
    fn expected_token(&self, token: &str) -> ParseError {
        ParseError {
            code: "expected_token",
            message: format!("Expected token {token}"),
            span: Span::new(self.position as u32, self.position as u32),
        }
    }

    fn at_close(&self) -> bool {
        self.close
            .is_some_and(|close| self.b[self.position..self.end].starts_with(close))
    }

    fn eat(&mut self, c: u8) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.position += 1;
        }
        found
    }

    fn peek(&self) -> Option<u8> {
        (self.position < self.end).then(|| self.b[self.position])
    }

    const fn span(&self, start_offset: usize) -> Span {
        Span::new(start_offset as u32, self.position as u32)
    }

    /// Whether `c` is whitespace: JavaScript's `\s` as Svelte reads it, or `PostCSS`'s ASCII
    /// whitespace in [`parse_for_lint`].
    const fn is_space(&self, c: char) -> bool {
        if self.tolerant {
            c.is_ascii_whitespace()
        } else {
            is_ecmascript_whitespace(c)
        }
    }

    /// The length of the whitespace character at `at`, or 0.
    fn space(&self, at: usize) -> usize {
        match self.b.get(at) {
            Some(c) if c.is_ascii() => usize::from(at < self.end && self.is_space(char::from(*c))),
            _ => self
                .source_text
                .get(at..self.end)
                .and_then(|rest| rest.chars().next())
                .filter(|c| self.is_space(*c))
                .map_or(0, char::len_utf8),
        }
    }

    fn whitespace(&mut self) {
        let start = self.position;
        loop {
            let length = self.space(self.position);
            if length == 0 {
                break;
            }
            self.position += length;
        }
        if self.position != start {
            self.whitespace.push(self.span(start));
        }
    }

    fn skip_trivia(&mut self) -> R<()> {
        loop {
            self.whitespace();
            if !self.comment()? {
                return Ok(());
            }
        }
    }

    /// Skips one comment, and tells whether there was one.
    fn comment(&mut self) -> R<bool> {
        let rest = &self.source_text[self.position..self.end];
        // Only a linter's reading skips an HTML comment whole; Svelte reads `<!--` as a token.
        let (close, open) = if self.tolerant && rest.starts_with("<!--") {
            ("-->", 4)
        } else if rest.starts_with("/*") {
            ("*/", 2)
        } else if self.scss && rest.starts_with("//") {
            let line = rest.find(['\n', '\r', '\u{c}']).unwrap_or(rest.len());
            self.position += line;
            return Ok(true);
        } else {
            return Ok(false);
        };
        let start = self.position;
        let Some(i) = rest[open..].find(close) else {
            self.position = self.end;
            return Err(self.expected_token(close));
        };
        self.position += open + i + close.len();
        if open == 2 {
            self.comments.push(self.span(start));
        }
        Ok(true)
    }

    /// At the `(` of a `url(`, steps past where Svelte's `read_value` ends it: the first
    /// unescaped `)`, even one in quotes, then past any quote left open.
    fn url_argument(&mut self) -> bool {
        let mut name_end = self.position;
        for comment in self.comments.iter().rev() {
            if comment.end_offset as usize != name_end {
                break;
            }
            name_end = comment.start_offset as usize;
        }
        if !self.b[name_end.saturating_sub(3)..name_end].eq_ignore_ascii_case(b"url") {
            return false;
        }
        let mut quote = None;
        let mut closed = false;
        let mut at = self.position + 1;
        while at < self.end {
            let c = self.b[at];
            at += 1;
            match c {
                b'\\' => at += 1,
                _ if Some(c) == quote => quote = None,
                b')' => closed = true,
                b'"' | b'\'' if quote.is_none() => quote = Some(c),
                _ => {}
            }
            if closed && quote.is_none() {
                break;
            }
        }
        self.position = at.min(self.end);
        true
    }

    fn skip_balanced_until(&mut self, stops: &[u8]) -> R<()> {
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            if depth == 0 && stops.contains(&c) {
                return Ok(());
            }
            if self.space(self.position) > 0 {
                self.whitespace();
                continue;
            }
            if c == b'/' && self.b.get(self.position + 1) == Some(&b'*') {
                self.skip_trivia()?;
                continue;
            }
            if self.scss && c == b'#' && self.b.get(self.position + 1) == Some(&b'{') {
                self.position += 2;
                self.skip_balanced_until(b"}")?;
                self.eat(b'}');
                continue;
            }
            match c {
                b'"' | b'\'' => {
                    self.string()?;
                    continue;
                }
                b'(' if self.url_argument() => continue,
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.position += 1;
        }
        Ok(())
    }

    /// A rule, or nothing for a declaration or a block without a selector, as `PostCSS` reads
    /// them; a `;` or `}` after a declaration is left for the caller.
    fn tolerant_item(&mut self) -> R<Option<Rule>> {
        let start = self.position;
        let end = self.tolerant_item_end();
        if self.b.get(end) != Some(&b'{') {
            // A `;` or `}` here ends nothing: step over it.
            self.position = if end == start { end + 1 } else { end };
            return Ok(None);
        }
        if self.trim(Span::new(start as u32, end as u32)).is_empty() {
            self.position = end + 1;
            self.skip_balanced_until(b"}")?;
            self.expect(b'}')?;
            return Ok(None);
        }
        // ESLint still lints a rule whose selector its parser cannot read.
        let selectors = self.attempt(Self::rule_selectors).unwrap_or_else(|| {
            self.position = end;
            Vec::new()
        });
        self.style_rule_with(start, selectors).map(Some)
    }

    /// What `read` reads, or nothing, with the reader back where it was, on its error.
    fn attempt<T>(&mut self, read: impl FnOnce(&mut Self) -> R<T>) -> Option<T> {
        let mark = (
            self.position,
            self.comments.len(),
            self.whitespace.len(),
            self.comment_closers.len(),
            self.selector_count,
            self.relative_count,
        );
        let read = read(self).ok();
        if read.is_none() {
            self.position = mark.0;
            self.comments.truncate(mark.1);
            self.whitespace.truncate(mark.2);
            self.comment_closers.truncate(mark.3);
            self.selector_count = mark.4;
            self.relative_count = mark.5;
        }
        read
    }

    /// The first `;`, `{` or `}` outside brackets, strings and comments, or the end.
    fn tolerant_item_end(&self) -> usize {
        let mut at = self.position;
        let mut depth = 0usize;
        while at < self.end {
            let c = self.b[at];
            let next = self.b.get(at + 1).copied();
            match c {
                b'\\' => at += 1,
                b'"' | b'\'' => {
                    at += 1;
                    while at < self.end && self.b[at] != c {
                        at += usize::from(self.b[at] == b'\\') + 1;
                    }
                }
                b'/' if next == Some(b'*') => {
                    at = self.source_text[at + 2..self.end]
                        .find("*/")
                        .map_or(self.end, |i| at + i + 3);
                }
                b'/' if self.scss && depth == 0 && next == Some(b'/') => {
                    at = self.source_text[at..self.end]
                        .find(['\n', '\r', '\u{c}'])
                        .map_or(self.end, |i| at + i);
                }
                b'#' if self.scss && next == Some(b'{') => {
                    at = self.source_text[at..self.end]
                        .find('}')
                        .map_or(self.end, |i| at + i);
                }
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth = depth.saturating_sub(1),
                b';' | b'{' | b'}' if depth == 0 => return at,
                _ => {}
            }
            at += 1;
        }
        self.end
    }

    fn rules(&mut self, nested: bool) -> R<Vec<Rule>> {
        let mut rules = Vec::new();
        loop {
            self.skip_trivia()?;
            if !nested && self.markup_comment_token() {
                continue;
            }
            match self.peek() {
                None if !nested => return Ok(rules),
                Some(_) if !nested && self.at_close() => return Ok(rules),
                None => return Err(self.expected_token("}")),
                Some(b'}') if nested => return Ok(rules),
                Some(b'@') => push(&mut rules, self.at_rule()?),
                Some(_) if self.tolerant => {
                    if let Some(rule) = self.tolerant_item()? {
                        push(&mut rules, rule);
                    }
                }
                Some(_) => push(&mut rules, self.style_rule()?),
            }
        }
    }

    /// Steps over a `<!--` or `-->`, which Svelte ignores between the rules of a sheet and only
    /// there.
    fn markup_comment_token(&mut self) -> bool {
        if self.tolerant {
            return false;
        }
        let rest = &self.b[self.position..self.end];
        let length = if rest.starts_with(b"<!--") {
            4
        } else if rest.starts_with(b"-->") {
            3
        } else {
            return false;
        };
        self.position += length;
        true
    }

    fn at_rule(&mut self) -> R<Rule> {
        let start_offset = self.position;
        self.position += 1;
        // PostCSS reads any word as the name of an at-rule.
        let name = if self.tolerant {
            self.ident()
        } else {
            self.identifier()?
        };
        let prelude_start_offset = self.position;
        self.skip_balanced_until(b"{;}")?;
        let prelude = self.trim(self.span(prelude_start_offset));
        let keyframes =
            crate::properties::without_browser_prefix(name.text(self.source_text)) == "keyframes";
        match self.peek() {
            Some(b';') => {
                self.position += 1;
                Ok(Rule {
                    identifier: None,
                    parent: self.current_rule,
                    span: self.span(start_offset),
                    kind: RuleKind::At {
                        name,
                        prelude,
                        block: None,
                        keyframes,
                    },
                    declarations: Box::default(),
                    children: Box::default(),
                })
            }
            Some(b'{') => {
                let block_start_offset = self.position;
                self.position += 1;
                let (declarations, children) = if keyframes {
                    (Vec::new(), self.keyframes()?)
                } else {
                    self.body()?
                };
                self.expect(b'}')?;
                Ok(Rule {
                    identifier: None,
                    parent: self.current_rule,
                    span: self.span(start_offset),
                    kind: RuleKind::At {
                        name,
                        prelude,
                        block: Some(self.span(block_start_offset)),
                        keyframes,
                    },
                    declarations: declarations.into_boxed_slice(),
                    children: children.into_boxed_slice(),
                })
            }
            _ => Err(self.expected_token(";")),
        }
    }

    fn trim(&self, s: Span) -> Span {
        let t = s.text(self.source_text);
        let rest = t.trim_start_matches(|c| self.is_space(c));
        let lead = t.len() - rest.len();
        // Measured on what the leading trim left, so an all-whitespace span is not trimmed twice.
        let trail = rest.len() - rest.trim_end_matches(|c| self.is_space(c)).len();
        Span::new(s.start_offset + lead as u32, s.end_offset - trail as u32)
    }

    fn expect(&mut self, c: u8) -> R<()> {
        if self.peek() != Some(c) {
            return Err(self.expected_token(&char::from(c).to_string()));
        }
        self.position += 1;
        Ok(())
    }

    fn style_rule(&mut self) -> R<Rule> {
        let start_offset = self.position;
        let selectors = self.rule_selectors()?;
        self.style_rule_with(start_offset, selectors)
    }

    fn rule_selectors(&mut self) -> R<Vec<ComplexSelector>> {
        let previous_parent = self.selector_parent;
        self.selector_parent = self.current_rule;
        let selectors = self.selector_list(false);
        self.selector_parent = previous_parent;
        selectors
    }

    /// The block of a style rule whose selectors end at the `{`.
    fn style_rule_with(&mut self, start_offset: usize, selectors: Vec<ComplexSelector>) -> R<Rule> {
        let identifier = RuleIdentifier::new(self.rule_count);
        self.rule_count += 1;
        let parent = self.current_rule;
        let previous_parent = self.selector_parent;
        self.selector_parent = parent;
        let block_start_offset = self.position;
        self.position += 1;
        self.current_rule = Some(identifier);
        let (declarations, children) = self.body()?;
        self.expect(b'}')?;
        self.current_rule = parent;
        self.selector_parent = previous_parent;
        Ok(Rule {
            identifier: Some(identifier),
            parent,
            span: self.span(start_offset),
            kind: RuleKind::Style {
                selectors: selectors.into_boxed_slice(),
                block: self.span(block_start_offset),
            },
            declarations: declarations.into_boxed_slice(),
            children: children.into_boxed_slice(),
        })
    }

    fn keyframes(&mut self) -> R<Vec<Rule>> {
        let mut frames = Vec::new();
        loop {
            self.skip_trivia()?;
            if self.peek() == Some(b'}') {
                return Ok(frames);
            }
            let start = self.position;
            self.skip_balanced_until(b"{")?;
            let prelude = self.span(start);
            let block = self.position;
            self.expect(b'{')?;
            let (declarations, children) = self.body()?;
            self.expect(b'}')?;
            push(
                &mut frames,
                Rule {
                    identifier: None,
                    parent: self.current_rule,
                    span: self.span(start),
                    kind: RuleKind::Keyframe {
                        prelude,
                        block: self.span(block),
                    },
                    declarations: declarations.into_boxed_slice(),
                    children: children.into_boxed_slice(),
                },
            );
        }
    }
}

fn push<T>(values: &mut Vec<T>, value: T) {
    if values.len() <= 1 {
        values.reserve_exact(1);
    }
    values.push(value);
}

#[cfg(test)]
mod tests;
