use oxc_ast::ast::FormalParameter;
use rsvelte_typescript_tree::PatternIdentifier;

use super::whitespace::trim_whitespace_start;
use super::{ParseResult, Parser};

impl<'a> Parser<'a, '_> {
    pub(super) fn pattern(&mut self) -> ParseResult<PatternIdentifier> {
        let pattern = self.read_pattern()?;
        Ok(self.builder.keep_pattern(pattern))
    }

    /// The pattern here and its type annotation, for a caller that takes it apart. oxc decides
    /// where it ends, as acorn does.
    pub(super) fn read_pattern(&mut self) -> ParseResult<FormalParameter<'a>> {
        if !matches!(self.peek(), Some(b'{' | b'[')) {
            let len = self.binding_name_len()?;
            if len == 0 {
                return self.err(
                    "expected_pattern",
                    "Expected identifier or destructure pattern",
                );
            }
            let typed =
                self.typescript && trim_whitespace_start(&self.rest()[len..]).starts_with(':');
            if !typed {
                return self.binding_name(len);
            }
        }
        self.pattern_before(self.source_text.len())
    }

    /// The name of `len` bytes here, as a pattern.
    pub(super) fn binding_name(&mut self, len: usize) -> ParseResult<FormalParameter<'a>> {
        self.pattern_before(self.position + len)
    }

    fn pattern_before(&mut self, limit: usize) -> ParseResult<FormalParameter<'a>> {
        let start = self.position as u32;
        let (pattern, end) = (self.builder)
            .read_pattern_at(start, limit as u32, self.source_type())
            .map_err(|error| self.template_failure(error))?;
        self.javascript_region(start, end);
        Ok(pattern)
    }
}
