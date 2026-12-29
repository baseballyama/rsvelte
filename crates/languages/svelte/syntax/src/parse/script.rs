use std::ops::Range;

use oxc_span::SourceType;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::characters::is_ecmascript_whitespace;
use rsvelte_kernel::source::positions::Span;
use rsvelte_markup_syntax::script_language::is_typescript;
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_typescript_tree::{Holes, ProgramIdentifier, SyntaxError, TreeBuilder};

use super::javascript::javascript_failure;
use super::{ParseResult, Parser, Recording, Scripts};
use crate::syntax_tree::{Script, Style, TagAttributes, TokenType, tag_attribute_end};

/// The language a script element's attributes give it: `Some(true)` for `lang="ts"`, `None`
/// without a `lang`.
fn lang_is_typescript(source_text: &str, attributes: &[TagAttributes]) -> Option<bool> {
    let (_, value) = attributes
        .iter()
        .find(|(name, _)| name.text(source_text) == "lang")?;
    Some(value.is_some_and(|v| is_typescript(v.text(source_text))))
}

/// Whether `offset` is in the content of a `<script>` element. svelte-eslint-parser reads those
/// itself and blanks them before Svelte parses the rest, so an error there is not Svelte's.
pub(super) fn in_script_content(source_text: &str, offset: usize) -> bool {
    (script_elements(source_text).map(|(_, content)| content))
        .take_while(|content| content.start <= offset)
        .any(|content| offset <= content.end)
}

/// Each `<script>` element outside a comment, as svelte-eslint-parser's scan of the text finds
/// it without parsing the markup: what its start tag holds after the name, and its content.
fn script_elements(source_text: &str) -> impl Iterator<Item = (&str, Range<usize>)> {
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let rest = &source_text[from..];
            let i = memchr::memchr(b'<', rest.as_bytes())?;
            let at = &rest[i..];
            if let Some(body) = at.strip_prefix("<!--") {
                from += i + 4 + memchr::memmem::find(body.as_bytes(), b"-->")? + 3;
                continue;
            }
            from += i + 1;
            let Some(after) = at.strip_prefix("<script") else {
                continue;
            };
            if !after.starts_with(|c| is_ecmascript_whitespace(c) || c == '>') {
                continue;
            }
            let open = after.find('>')?;
            let start = from + "script".len() + open + 1;
            let end = memchr::memmem::find(&source_text.as_bytes()[start..], b"</script")
                .map_or(source_text.len(), |len| start + len);
            from = end;
            return Some((&after[..open], start..end));
        }
    })
}

/// Upstream `read_script`'s `get_context`: `module`, or the legacy `context="module"`.
fn is_module(source_text: &str, attributes: &[TagAttributes]) -> bool {
    attributes.iter().any(|(name, value)| {
        let name = name.text(source_text);
        name == "module"
            || (name == "context" && value.is_some_and(|v| v.text(source_text) == "module"))
    })
}

/// The attribute names a script element may not carry, which Svelte keeps for itself.
const RESERVED_SCRIPT_ATTRIBUTES: &[&str] = &["server", "client", "worker", "test", "default"];

impl Parser<'_, '_> {
    pub(super) fn script_or_style(&mut self, start_offset: usize, name: &str) -> ParseResult<()> {
        let attributes = self.open_tag_attributes()?;
        if name == "script" {
            self.script(start_offset, attributes)
        } else {
            self.style(start_offset, attributes)
        }
    }

    fn open_tag_attributes(&mut self) -> ParseResult<Vec<TagAttributes>> {
        let mut attributes = Vec::new();
        self.unique_names.clear();
        loop {
            self.skip_ws();
            match self.peek() {
                // Upstream reads no name at the end of the input, but for the loose parser, and
                // then requires the `>`.
                None if self.loose() => return self.expected_token(">"),
                None => return self.unexpected_eof(),
                Some(b'>') => {
                    self.eat_token(TokenType::TagEnd, 1);
                    return Ok(attributes);
                }
                Some(_) => {
                    let name_start = self.position;
                    self.position += super::attribute::attribute_name_len(self.rest());
                    if self.position == name_start {
                        return self.expected_token(">");
                    }
                    let name = Span::new(name_start as u32, self.position as u32);
                    self.token(TokenType::AttributeName, name_start);
                    let value = if self.peek() == Some(b'=') {
                        self.eat_token(TokenType::Eq, 1);
                        self.skip_ws();
                        Some(self.static_attribute_value()?)
                    } else {
                        None
                    };
                    if matches!(self.peek(), Some(b'"' | b'\'')) {
                        return self.expected_token("=");
                    }
                    let span = Span::new(name.start_offset, self.position as u32);
                    self.unique(super::attribute::Unique::Attribute, name, span)?;
                    attributes.push((name, value));
                }
            }
        }
    }

    /// Upstream's `regex_attribute_value`, `/(?:"([^"]*)"|'([^'])*'|([^>\s]+))/y`: a quoted
    /// value, else the text up to whitespace or a `>`, whose first and last characters it drops
    /// when it starts with a quote.
    fn static_attribute_value(&mut self) -> ParseResult<Span> {
        let rest = self.rest();
        let quote = rest
            .as_bytes()
            .first()
            .copied()
            .filter(|q| matches!(q, b'"' | b'\''));
        let closed =
            quote.and_then(|q| memchr::memchr(q, &rest.as_bytes()[1..]).map(|len| len + 2));
        let len = closed.unwrap_or_else(|| {
            rest.find(|c| is_ecmascript_whitespace(c) || c == '>')
                .unwrap_or(rest.len())
        });
        if len == 0 {
            return self.err("expected_attribute_value", "Expected attribute value");
        }
        let start = self.position;
        let end = start + len;
        let Some(q) = quote else {
            self.position = end;
            self.words(TokenType::AttributeText, start);
            return Ok(Span::new(start as u32, end as u32));
        };
        let quote_token = super::attribute::quote_token(q);
        self.eat_token(quote_token, 1);
        self.position = (end - 1).max(start + 1);
        self.words(TokenType::AttributeText, start + 1);
        // The closing quote, or the character upstream drops in its place.
        if end > self.position {
            let last = if closed.is_some() {
                quote_token
            } else {
                TokenType::AttributeText
            };
            self.eat_token(last, end - self.position);
        }
        let inner_end = (end - 1) as u32;
        Ok(Span::new((start as u32 + 1).min(inner_end), inner_end))
    }

    /// Upstream `read_script`'s checks of each attribute, which it makes once the script parses:
    /// a reserved name, a `module` with a value, and a `context` that is not `"module"`.
    fn script_attributes(&self, attributes: &[TagAttributes]) -> ParseResult<()> {
        for &(name, value) in attributes {
            let text = name.text(self.source_text);
            // A quoted value starts past `="`, and the attribute ends past its closing quote.
            let span = Span::new(
                name.start_offset,
                tag_attribute_end(self.source_text, (name, value)),
            );
            if RESERVED_SCRIPT_ATTRIBUTES.contains(&text) {
                return Self::err_at(
                    span,
                    "script_reserved_attribute",
                    format!("The `{text}` attribute is reserved and cannot be used"),
                );
            }
            if text == "module" && value.is_some() {
                return Self::err_at(
                    span,
                    "script_invalid_attribute_value",
                    "If the `module` attribute is supplied, it must be a boolean attribute",
                );
            }
            if text == "context" && value.is_none_or(|v| v.text(self.source_text) != "module") {
                return Self::err_at(
                    span,
                    "script_invalid_context",
                    "If the context attribute is supplied, its value must be \"module\"",
                );
            }
        }
        Ok(())
    }

    fn raw_text(&mut self, tag: &str) -> ParseResult<Span> {
        let close = match tag {
            "script" => "</script",
            "style" => "</style",
            _ => unreachable!("only script and style have raw top-level content"),
        };
        // Upstream's `read_until` fails at the end of the input before it reads, but for the loose
        // parser.
        if self.rest().is_empty() && !self.loose() {
            return self.unexpected_eof();
        }
        let start_offset = self.position;
        let mut from = 0;
        let len = loop {
            let Some(next) =
                memchr::memmem::find(&self.rest().as_bytes()[from..], close.as_bytes())
            else {
                return if tag == "script" {
                    let end = self.source_text.len() as u32;
                    Self::err_at(
                        Span::new(end, end),
                        "element_unclosed",
                        "`<script>` was left open",
                    )
                } else {
                    self.expected_token("</style")
                };
            };
            let at = from + next;
            let suffix = &self.rest()[at + close.len()..];
            let whitespace = super::whitespace::whitespace_len(suffix);
            if suffix.as_bytes().get(whitespace) == Some(&b'>') {
                break at;
            }
            from = at + close.len();
        };
        self.position += len;
        Ok(Span::new(start_offset as u32, (start_offset + len) as u32))
    }

    /// `</style`, and the `>` after it if there is one: upstream reads the rest as the template's.
    fn close_style(&mut self) {
        self.eat_token(TokenType::EndTagOpen, 2);
        self.eat_token(TokenType::TagName, "style".len());
        let whitespace = super::whitespace::whitespace_len(self.rest());
        if self.rest().as_bytes().get(whitespace) == Some(&b'>') {
            self.skip_ws();
            self.eat_token(TokenType::TagEnd, 1);
        }
    }

    fn close_script(&mut self) {
        self.eat_token(TokenType::EndTagOpen, 2);
        self.eat_token(TokenType::TagName, "script".len());
        self.skip_ws();
        self.eat_token(TokenType::TagEnd, 1);
    }

    /// The script's program as Prettier's Svelte plugin and svelte-eslint-parser read it: as the
    /// compiler reads it, else as TypeScript, else what oxc recovered of it, else empty, keeping
    /// its TypeScript errors; and whether it is TypeScript. [`Scripts::ReadAsPrettier`] reads it
    /// as TypeScript first, as the plugin's `babel-ts` does.
    fn program_read_as_typescript(
        &mut self,
        content: Span,
        source_type: SourceType,
    ) -> Result<(ProgramIdentifier, bool), SyntaxError> {
        let typescript = SourceType::ts().with_module(true);
        let plugin = self.scripts == Scripts::ReadAsPrettier;
        let read = |builder: &mut TreeBuilder<'_>| {
            if source_type.is_typescript() || plugin {
                let source_type = if source_type.is_typescript() {
                    source_type
                } else {
                    typescript
                };
                return builder
                    .program_or_errors(content, source_type)
                    .map(|p| (p, true));
            }
            builder.program(content, source_type).map_or_else(
                |_| {
                    builder
                        .program_or_errors(content, typescript)
                        .map(|p| (p, true))
                },
                |program| Ok((program, false)),
            )
        };
        let read = if plugin {
            self.builder.read_unread_by_acorn(read)
        } else {
            read(self.builder)
        };
        let rejected = match read {
            Ok(read) => return Ok(read),
            Err(rejected) => rejected,
        };
        self.component
            .script_typescript_errors
            .extend(rejected.errors);
        // typescript-eslint tolerates some of oxc's errors, and the rules read the rest.
        if let Some(program) = rejected.recovered {
            return Ok((program, true));
        }
        let end = content.end_offset;
        let program = self.builder.program(Span::new(end, end), source_type)?;
        Ok((program, source_type.is_typescript()))
    }

    /// The script's program as svelte-check's checker reads it, as TypeScript's tolerant parser
    /// reads it, keeping its errors; whether it is TypeScript; and the text no statement reads.
    fn program_read_as_checked(&mut self, content: Span) -> (ProgramIdentifier, bool, Holes) {
        // TypeScript reads a JavaScript file with JSX, and its TypeScript syntax as an error.
        let source_type = if self.typescript {
            SourceType::ts()
        } else {
            SourceType::tsx()
        }
        .with_module(true);
        let read = (self.builder).program_with_holes(content, source_type);
        self.component.script_typescript_errors.extend(read.errors);
        (read.program, self.typescript, read.holes)
    }

    fn script(&mut self, start_offset: usize, attributes: Vec<TagAttributes>) -> ParseResult<()> {
        let module = is_module(self.source_text, &attributes);
        if self.lang_read.is_none() {
            self.lang_read = lang_is_typescript(self.source_text, &attributes);
        }
        let typescript = self.typescript;
        let content = self.raw_text("script")?;
        let duplicate = if module {
            self.component.module.is_some()
        } else {
            self.component.instance.is_some()
        };
        let source_type = self.source_type();
        let whole = |(program, typescript)| (program, typescript, Holes::default());
        let (program, typescript, holes) = match self.scripts {
            Scripts::Read => self
                .builder
                .program(content, source_type)
                .map(|p| whole((p, typescript))),
            Scripts::Left => (self.builder)
                .program(
                    Span::new(content.end_offset, content.end_offset),
                    source_type,
                )
                .map(|p| whole((p, typescript))),
            Scripts::ReadAsTypeScript | Scripts::ReadAsPrettier => self
                .program_read_as_typescript(content, source_type)
                .map(whole),
            Scripts::ReadAsChecked => Ok(self.program_read_as_checked(content)),
        }
        .map_err(javascript_failure)?;
        self.script_attributes(&attributes)?;
        // Upstream parses the script before it checks for another.
        if duplicate {
            return Self::err_at(
                Span::new(start_offset as u32, start_offset as u32),
                "script_duplicate",
                "A component can have a single top-level `<script>` element and/or a single \
                 top-level `<script module>` element",
            );
        }
        self.script_region(content);
        // Svelte only strips `generics`, so a list that does not parse is left out, as
        // `svelte-eslint-parser` does; read after the program's tokens are taken.
        let generics = (!module && self.typescript && self.scripts != Scripts::Left)
            .then(|| {
                let (_, value) = attributes
                    .iter()
                    .find(|(name, _)| name.text(self.source_text) == "generics")?;
                let value = (*value)?;
                (self.builder)
                    .read_unread_by_acorn(|builder| builder.type_parameters(value, source_type))
                    .ok()
            })
            .flatten();
        self.close_script();
        let span = Span::new(start_offset as u32, self.position as u32);
        let script = Script {
            span,
            attributes,
            content,
            program,
            typescript,
            generics,
            holes,
        };
        if module {
            self.component.module = Some(script);
        } else {
            self.component.instance = Some(script);
        }
        Ok(())
    }

    fn style(&mut self, start_offset: usize, attributes: Vec<TagAttributes>) -> ParseResult<()> {
        let (content, sheet) = match self.unparsed_style() {
            Some(read) => read,
            None => self.parsed_style()?,
        };
        if self.component.style.is_some() {
            return Self::err_at(
                Span::new(start_offset as u32, start_offset as u32),
                "style_duplicate",
                "A component can have a single top-level `<style>` element",
            );
        }
        if self.recording != Recording::None {
            self.component.tokens.push(TokenType::Stylesheet, content);
        }
        self.close_style();
        self.component.style = Some(Style {
            span: Span::new(start_offset as u32, self.position as u32),
            attributes,
            content,
            sheet,
        });
        Ok(())
    }

    /// The sheet's content as Prettier's Svelte plugin reads it: the plugin takes the content out
    /// up to the first `</style\s*>` before Svelte parses, so Svelte reads an empty sheet. Without
    /// that close the plugin leaves the sheet to Svelte.
    fn unparsed_style(&mut self) -> Option<(Span, Result<StyleSheet, Diagnostic>)> {
        if self.scripts != Scripts::ReadAsPrettier {
            return None;
        }
        let start = self.position;
        let Ok(content) = self.raw_text("style") else {
            self.position = start;
            return None;
        };
        let at = Span::new(content.end_offset, content.end_offset);
        let sheet = rsvelte_stylesheet_syntax::parse(self.source_text, at)
            .map_err(|e| super::svelte_error(e.code, e.message, e.span));
        Some((content, sheet))
    }

    /// The sheet as upstream reads it, and its content.
    fn parsed_style(&mut self) -> ParseResult<(Span, Result<StyleSheet, Diagnostic>)> {
        // The sheet ends at the first `</style` between its rules, as upstream reads it; one that
        // does not parse ends at the first closing tag, so the rest of the component still parses.
        // Svelte parses the template without its trailing whitespace, so an open sheet ends there.
        let sheet = rsvelte_stylesheet_syntax::parse_until(
            self.source_text,
            self.position as u32,
            "</style",
        )
        .map_err(|e| super::svelte_error(e.code, e.message, e.span));
        let content = match &sheet {
            Ok(sheet)
                if self.source_text[sheet.content.end_offset as usize..].starts_with("</style") =>
            {
                self.position = sheet.content.end_offset as usize;
                sheet.content
            }
            Ok(sheet) => {
                self.position = sheet.content.end_offset as usize;
                return self.expected_token("</style");
            }
            // Without a closing tag Svelte has nothing to go on but the sheet's own error.
            Err(error) => match self.raw_text("style") {
                Ok(content) => content,
                Err(_) => return Err(error.clone()),
            },
        };
        Ok((content, sheet))
    }
}

#[cfg(test)]
mod tests;
