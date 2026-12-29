//! Selectors as Svelte reads them, with its errors at its positions. Where Svelte rejects a
//! selector that CSS allows (a comment between compounds, an `An+B` its pattern misses, a
//! namespace prefix), the selector parses.

use rsvelte_kernel::source::positions::Span;

use super::{Dialect, ParseError, Parser, R, push};
use crate::syntax_tree::{
    AttributeOperator, Combinator, ComplexSelector, Matcher, RelativeSelector, Simple, SimpleList,
};

impl Parser<'_> {
    /// Ends before the `{` of the block, or before the `)` of a pseudo-class.
    pub(super) fn selector_list(&mut self, inside_pseudo: bool) -> R<Vec<ComplexSelector>> {
        let mut selectors = Vec::new();
        let close = if inside_pseudo { b')' } else { b'{' };
        self.skip_trivia()?;
        loop {
            // ESLint's selector parser reads an empty selector in a list.
            let empty = self.tolerant && matches!(self.peek(), Some(c) if c == b',' || c == close);
            if !empty {
                push(&mut selectors, self.complex(inside_pseudo)?);
                self.skip_trivia()?;
            }
            if self.peek() == Some(close) {
                return Ok(selectors);
            }
            let comma = self.position as u32;
            self.expect(b',')?;
            if !empty {
                selectors
                    .last_mut()
                    .expect("a selector precedes the comma")
                    .comma = Some(Span::new(comma, comma + 1));
            }
            self.skip_trivia()?;
        }
    }

    fn complex(&mut self, inside_pseudo: bool) -> R<ComplexSelector> {
        let id = self.selector_count;
        self.selector_count += 1;
        let start_offset = self.position;
        let mut combinator = if self.at_combinator() && !(inside_pseudo && self.nth().is_some()) {
            Some(self.combinators(inside_pseudo)?)
        } else {
            None
        };
        let mut parts = Vec::new();
        loop {
            push(&mut parts, self.relative(combinator, inside_pseudo)?);
            let end = self.position;
            let comments = self.comments.len();
            let whitespace = self.whitespace.len();
            self.skip_trivia()?;
            let ends = self.ends_selector(inside_pseudo);
            self.position = end;
            self.comments.truncate(comments);
            self.whitespace.truncate(whitespace);
            if ends {
                break;
            }
            combinator = Some(self.combinators(inside_pseudo)?);
            if self.tolerant && self.ends_selector(inside_pseudo) {
                break;
            }
        }
        if parts
            .iter()
            .any(|part| part.simple.iter().any(Simple::has_nesting))
        {
            for part in &mut parts {
                part.implicit_parent = false;
            }
        }
        let mut global = false;
        for part in &mut parts {
            global |= part
                .simple
                .iter()
                .any(|s| s.is_global_block(self.source_text));
            part.global = global;
        }
        Ok(ComplexSelector {
            id,
            span: self.span(start_offset),
            comma: None,
            parts: parts.into_boxed_slice(),
        })
    }

    fn ends_selector(&self, inside_pseudo: bool) -> bool {
        matches!(
            (self.peek(), inside_pseudo),
            (Some(b','), _) | (Some(b'{'), false) | (Some(b')'), true)
        )
    }

    fn at(&self, text: &[u8]) -> bool {
        self.b[self.position..self.end].starts_with(text)
    }

    fn at_combinator(&self) -> bool {
        matches!(self.peek(), Some(b'>' | b'+' | b'~')) || self.at(b"||")
    }

    /// The bar of a namespace prefix, which a column combinator `||` is not.
    fn at_namespace_bar(&self) -> bool {
        self.peek() == Some(b'|') && !self.at(b"||")
    }

    fn starts_compound(&self) -> bool {
        match self.peek() {
            Some(b'&' | b'*' | b'#' | b'.' | b':' | b'[' | b'\\') => true,
            Some(b'|') => self.at_namespace_bar(),
            Some(_) => self.starts_identifier(self.position),
            None => false,
        }
    }

    /// The combinators between two compounds, of which Svelte keeps the last, as in `a > + b`.
    fn combinators(&mut self, inside_pseudo: bool) -> R<(Combinator, Span)> {
        // Svelte reads a name where a comment follows the whitespace before a compound.
        let mut comment = None;
        let mut spaced = None;
        let mut explicit = None;
        loop {
            let start = self.position;
            self.whitespace();
            if self.position > start {
                spaced.get_or_insert_with(|| self.span(start));
            }
            let at = self.position;
            if self.comment()? {
                comment.get_or_insert(at);
                continue;
            }
            let (combinator, length) = match self.peek() {
                Some(b'>') => (Combinator::Child, 1),
                Some(b'+') => (Combinator::NextSibling, 1),
                Some(b'~') => (Combinator::SubsequentSibling, 1),
                Some(b'|') if self.at(b"||") => (Combinator::Column, 2),
                // ESLint's selector parser reads a bar that no name follows as a combinator.
                Some(b'|')
                    if self.tolerant
                        && self.b.get(self.position + 1) != Some(&b'*')
                        && !self.starts_identifier(self.position + 1) =>
                {
                    (Combinator::Descendant, 1)
                }
                _ => break,
            };
            self.position += length;
            explicit = Some((combinator, self.span(self.position - length)));
        }
        let combinator =
            explicit.or_else(|| spaced.map(|whitespace| (Combinator::Descendant, whitespace)));
        if let Some(combinator) = combinator
            && self.starts_compound()
        {
            return Ok(combinator);
        }
        if let Some(at) = comment {
            return Err(expected_identifier(at));
        }
        if explicit.is_some() && self.ends_selector(inside_pseudo) && !self.tolerant {
            return Err(ParseError {
                code: "css_selector_invalid",
                message: "Invalid selector".to_owned(),
                span: Span::new(self.position as u32, self.position as u32),
            });
        }
        // What follows is not a selector, which the compound after it reports.
        Ok(combinator.unwrap_or_else(|| (Combinator::Descendant, self.span(self.position))))
    }

    fn relative(
        &mut self,
        combinator: Option<(Combinator, Span)>,
        inside_pseudo: bool,
    ) -> R<RelativeSelector> {
        let id = self.relative_count;
        self.relative_count += 1;
        let start_offset = combinator.map_or(self.position, |(_, span)| span.start_offset as usize);
        let first = self.simple(inside_pseudo)?;
        let mut rest = Vec::new();
        while self.adjacent(inside_pseudo) {
            push(&mut rest, self.simple(inside_pseudo)?);
        }
        Ok(RelativeSelector {
            parent_rule: self.selector_parent,
            implicit_parent: true,
            global: false,
            id,
            combinator: combinator.map(|(combinator, _)| combinator),
            span: self.span(start_offset),
            simple: SimpleList::new(first, rest.into_boxed_slice()),
        })
    }

    /// Whether a simple selector of the same compound follows: Svelte reads one at any byte that
    /// is not whitespace, a comment, a combinator or the end of the selector.
    fn adjacent(&self, inside_pseudo: bool) -> bool {
        match self.peek() {
            Some(_) if self.space(self.position) > 0 => false,
            Some(b'>' | b'+' | b'~' | b',') => false,
            Some(b'{') => inside_pseudo,
            Some(b')') => !inside_pseudo,
            Some(b'|') => !self.at(b"||"),
            Some(b'/') => !self.at(b"/*"),
            Some(b'<') => !(self.tolerant && self.at(b"<!--")),
            None | Some(_) => true,
        }
    }

    fn simple(&mut self, inside_pseudo: bool) -> R<Simple> {
        let s = self.position;
        // Svelte reads an `An+B` in any pseudo-class.
        if inside_pseudo && let Some(length) = self.nth() {
            self.position += length;
            return Ok(Simple::Nth(self.span(s)));
        }
        let Some(c) = self.peek() else {
            return Err(if self.end == self.b.len() {
                ParseError {
                    code: "unexpected_eof",
                    message: "Unexpected end of input".to_owned(),
                    span: Span::new(s as u32, s as u32),
                }
            } else {
                expected_identifier(s)
            });
        };
        Ok(match c {
            b'&' => {
                self.position += 1;
                Simple::Nesting(self.span(s))
            }
            b'*' => {
                self.position += 1;
                if self.at_namespace_bar() {
                    self.position += 1;
                    self.namespaced(s)?
                } else {
                    Simple::Universal(self.span(s))
                }
            }
            b'#' => {
                self.position += 1;
                let name = self.name()?;
                Simple::Identifier {
                    span: self.span(s),
                    name,
                }
            }
            b'.' => {
                self.position += 1;
                let name = self.name()?;
                Simple::Class {
                    span: self.span(s),
                    name,
                }
            }
            b':' => self.pseudo_selector(s)?,
            b'[' => self.attribute_selector(s)?,
            // No namespace, which Svelte reads as a name that starts at the bar.
            b'|' if self.at_namespace_bar() => {
                if self.b.get(s + 1) != Some(&b'*') && !self.starts_identifier(s + 1) {
                    return Err(expected_identifier(s));
                }
                self.position += 1;
                self.namespaced(s)?
            }
            _ => {
                self.identifier()?;
                if self.at_namespace_bar() {
                    self.position += 1;
                    self.namespaced(s)?
                } else {
                    Simple::Type(self.span(s))
                }
            }
        })
    }

    fn namespaced(&mut self, start: usize) -> R<Simple> {
        let name_start = self.position;
        if self.peek() == Some(b'*') {
            self.position += 1;
        } else {
            self.identifier()?;
        }
        Ok(Simple::NamespacedType {
            span: self.span(start),
            name: self.span(name_start),
        })
    }

    fn attribute_selector(&mut self, s: usize) -> R<Simple> {
        self.position += 1;
        self.whitespace();
        let name = self.attribute_name()?;
        self.whitespace();
        let operator = match self.peek() {
            Some(b'=') => Some((AttributeOperator::Equal, 1)),
            Some(b'~') => Some((AttributeOperator::Includes, 2)),
            Some(b'|') => Some((AttributeOperator::Dash, 2)),
            Some(b'^') => Some((AttributeOperator::Prefix, 2)),
            Some(b'$') => Some((AttributeOperator::Suffix, 2)),
            Some(b'*') => Some((AttributeOperator::Substring, 2)),
            _ => None,
        }
        .filter(|(_, length)| self.b.get(self.position + length - 1) == Some(&b'='));
        let matcher = if let Some((operator, length)) = operator {
            self.position += length;
            self.whitespace();
            let quoted = matches!(self.peek(), Some(b'\'' | b'"'));
            Some(Matcher {
                operator,
                value: self.attribute_value()?,
                quoted,
            })
        } else {
            None
        };
        self.whitespace();
        let flags = self.position;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.position += 1;
        }
        let insensitive = match &self.source_text[flags..self.position] {
            "i" | "I" => Some(true),
            "s" | "S" => Some(false),
            _ => None,
        };
        self.whitespace();
        self.expect(b']')?;
        Ok(Simple::Attribute {
            span: self.span(s),
            name,
            matcher,
            insensitive,
        })
    }

    /// The local name after a namespace prefix, which CSS allows and Svelte does not read.
    fn attribute_name(&mut self) -> R<Span> {
        let start = self.position;
        if self.peek() == Some(b'*') {
            self.position += 1;
        } else {
            self.ident();
        }
        let prefixed = self.at_namespace_bar()
            && self.b.get(self.position + 1) != Some(&b'=')
            && self.starts_identifier(self.position + 1);
        if prefixed {
            self.position += 1;
        } else {
            self.position = start;
        }
        self.identifier()
    }

    /// A quoted value without its quotes, or the text up to whitespace or `]`.
    fn attribute_value(&mut self) -> R<Span> {
        if matches!(self.peek(), Some(b'\'' | b'"')) {
            let value = self.string()?;
            return Ok(Span::new(value.start_offset + 1, value.end_offset - 1));
        }
        let start = self.position;
        // An identifier character that is whitespace ends the value.
        self.word(|p, at| if p.space(at) > 0 { 0 } else { p.ident_char(at) });
        while let Some(c) = self.peek() {
            if c == b']' || self.space(self.position) > 0 {
                break;
            }
            self.position += if c == b'\\' { 2 } else { 1 }.min(self.end - self.position);
        }
        Ok(self.span(start))
    }

    fn pseudo_selector(&mut self, s: usize) -> R<Simple> {
        self.position += 1;
        let element = self.eat(b':');
        let name = self.identifier()?;
        let mut selectors = Vec::new();
        let arguments = if self.eat(b'(') {
            let a = self.position;
            let name = name.text(self.source_text);
            // A pseudo-element's argument is a selector list, as Svelte reads it.
            if element || matches!(name, "is" | "where" | "has" | "not" | "global") {
                selectors = self.selector_list(true)?;
                for selector in &mut selectors {
                    for part in &mut selector.parts {
                        part.implicit_parent = false;
                    }
                }
            } else if NTH.iter().any(|nth| name.eq_ignore_ascii_case(nth)) {
                if !self.tolerant {
                    self.selector_list(true)?;
                } else if self.attempt(|p| p.selector_list(true)).is_none() {
                    // ESLint's selector parser reads any argument of an `nth-*` pseudo-class.
                    self.skip_balanced_until(b")")?;
                }
            } else {
                self.skip_balanced_until(b")")?;
            }
            let arguments = self.span(a);
            self.expect(b')')?;
            Some(arguments)
        } else {
            None
        };
        Ok(if element {
            Simple::PseudoElement {
                span: self.span(s),
                name,
                selectors: selectors.into_boxed_slice(),
            }
        } else {
            Simple::PseudoClass {
                span: self.span(s),
                name,
                arguments,
                selectors: selectors.into_boxed_slice(),
            }
        })
    }

    /// The name of a class or an ID, which the lint's selector parser reads empty or from a digit.
    fn name(&mut self) -> R<Span> {
        if !self.tolerant {
            return self.identifier();
        }
        let start = self.position;
        loop {
            self.ident();
            // ESLint's selector parser reads a C1 control character as part of a word.
            match self.source_text[self.position..self.end].chars().next() {
                Some(c) if ('\u{80}'..'\u{a0}').contains(&c) => self.position += c.len_utf8(),
                _ => return Ok(self.span(start)),
            }
        }
    }

    /// The length of an `An+B`, and of the `of` and the whitespace after it, when the selector
    /// ends there or an `of` selector list follows.
    fn nth(&self) -> Option<usize> {
        let start = self.position;
        let rest = &self.b[start..self.end];
        let length = self.an_plus_b()?;
        if self.space(start + length) == 0
            && rest
                .get(length)
                .is_some_and(|c| self.ident_char(start + length) > 0 || *c == b'\\')
        {
            return None;
        }
        let spaces = self.trivia(start + length);
        let after = length + spaces;
        if matches!(rest.get(after), Some(b',' | b')')) {
            return Some(length);
        }
        let of = rest
            .get(after..after + 2)
            .is_some_and(|of| of.eq_ignore_ascii_case(b"of"));
        let end = start + after + 2;
        (spaces > 0 && of && (self.space(end) > 0 || self.ident_char(end) == 0))
            .then(|| after + 2 + self.spaces(end))
    }

    /// The length of `odd`, `even`, `B`, `An` or `An+B` as CSS Syntax 3 spells them.
    fn an_plus_b(&self) -> Option<usize> {
        let rest = &self.b[self.position..self.end];
        let word = |word: &[u8]| {
            rest.get(..word.len())
                .is_some_and(|w| w.eq_ignore_ascii_case(word))
                .then_some(word.len())
        };
        word(b"odd").or_else(|| word(b"even")).or_else(|| {
            let sign = usize::from(matches!(rest.first(), Some(b'+' | b'-')));
            let a = count(rest, sign, u8::is_ascii_digit);
            if !matches!(rest.get(sign + a), Some(b'n' | b'N')) {
                return (a > 0).then_some(sign + a);
            }
            let n = sign + a + 1;
            let operator = n + self.spaces(self.position + n);
            if !matches!(rest.get(operator), Some(b'+' | b'-')) {
                return Some(n);
            }
            let b = operator + 1 + self.spaces(self.position + operator + 1);
            let digits = count(rest, b, u8::is_ascii_digit);
            Some(if digits > 0 { b + digits } else { n })
        })
    }

    /// The length of the whitespace at `from`.
    fn spaces(&self, from: usize) -> usize {
        let mut at = from;
        loop {
            match self.space(at) {
                0 => return at - from,
                length => at += length,
            }
        }
    }

    /// The length of the whitespace and comments at `from`.
    fn trivia(&self, from: usize) -> usize {
        let mut at = from;
        loop {
            at += self.spaces(at);
            if !self.b[at..self.end].starts_with(b"/*") {
                return at - from;
            }
            match self.b[at + 2..self.end].windows(2).position(|w| w == b"*/") {
                Some(i) => at += i + 4,
                None => return at - from,
            }
        }
    }
}

fn count(rest: &[u8], from: usize, f: fn(&u8) -> bool) -> usize {
    rest.get(from..)
        .map_or(0, |rest| rest.iter().take_while(|c| f(c)).count())
}

/// The selector list of the `An+B of S` argument of an `nth-*` pseudo-class, as lint reads it.
///
/// The tree does not keep it, so that every simple selector stays small. Its names read through
/// the sheet's [`StyleSheet::text`](crate::StyleSheet::text), since the sheet's parse read them.
#[must_use]
pub fn nth_of_selectors(source_text: &str, simple: &Simple) -> Vec<ComplexSelector> {
    let Simple::PseudoClass {
        name,
        arguments: Some(arguments),
        ..
    } = simple
    else {
        return Vec::new();
    };
    let name = name.text(source_text);
    let of = arguments
        .text(source_text)
        .as_bytes()
        .windows(2)
        .any(|w| w.eq_ignore_ascii_case(b"of"));
    if !of || !NTH.iter().any(|nth| name.eq_ignore_ascii_case(nth)) {
        return Vec::new();
    }
    read_argument(source_text, *arguments, Some(Dialect::Standard)).unwrap_or_default()
}

/// The selector list Svelte reads in the argument of a pseudo-class, such as the `An+B` of
/// `:nth-child(2n)` or the `en` of `:lang(en)`, where the tree keeps no selectors.
///
/// The tree keeps only the selectors that match elements. Svelte rejects an argument that is not
/// a selector list, which the sheet's parse allows, and that argument reads as an empty list.
#[must_use]
pub fn argument_selectors(source_text: &str, simple: &Simple) -> Vec<ComplexSelector> {
    let Simple::PseudoClass {
        arguments: Some(arguments),
        ..
    } = simple
    else {
        return Vec::new();
    };
    read_argument(source_text, *arguments, None).unwrap_or_default()
}

/// Reads `arguments` again, up to the `)` after them, as the sheet's parse read them.
fn read_argument(
    source_text: &str,
    arguments: Span,
    lint: Option<Dialect>,
) -> Option<Vec<ComplexSelector>> {
    let (start, end) = (arguments.start_offset, arguments.end_offset + 1);
    let mut p = Parser::new(source_text, start as usize, end as usize, None, lint);
    p.attempt(|p| p.selector_list(true))
}

const NTH: [&str; 4] = [
    "nth-child",
    "nth-last-child",
    "nth-of-type",
    "nth-last-of-type",
];

pub(super) fn expected_identifier(at: usize) -> ParseError {
    ParseError {
        code: "css_expected_identifier",
        message: "Expected a valid CSS identifier".to_owned(),
        span: Span::new(at as u32, at as u32),
    }
}
