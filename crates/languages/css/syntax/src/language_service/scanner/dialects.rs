//! What `SCSSScanner` and `LESSScanner` scan before the CSS scanner does.

use super::{Scanner, Token, TokenType};

impl Scanner<'_> {
    /// `SCSSScanner.scanNext`, before the CSS scanner's.
    pub(super) fn scan_next_scss(&mut self, offset: usize) -> Option<Token> {
        if self.advance_if(b"$") {
            if self.ident() {
                return Some(self.token(TokenType::VariableName, offset));
            }
            self.position = offset;
        }
        let kind = if self.advance_if(b"#{") {
            TokenType::InterpolationFunction
        } else if self.advance_if(b"==") {
            TokenType::EqualsOperator
        } else if self.advance_if(b"!=") {
            TokenType::NotEqualsOperator
        } else if self.advance_if(b"<") {
            if self.advance_if(b"=") {
                TokenType::SmallerEqualsOperator
            } else {
                TokenType::Delim
            }
        } else if self.advance_if(b">") {
            if self.advance_if(b"=") {
                TokenType::GreaterEqualsOperator
            } else {
                TokenType::Delim
            }
        } else if self.advance_if(b"...") {
            TokenType::Ellipsis
        } else {
            return None;
        };
        Some(self.token(kind, offset))
    }

    /// `LESSScanner.scanNext`, before the CSS scanner's.
    pub(super) fn scan_next_less(&mut self, offset: usize) -> Option<Token> {
        let kind = if self.advance_if(b"`") {
            self.advance_while(|c| c != b'`');
            if self.advance_if(b"`") {
                TokenType::EscapedJavaScript
            } else {
                TokenType::BadEscapedJavaScript
            }
        } else if self.advance_if(b"...") {
            TokenType::Ellipsis
        } else {
            return None;
        };
        Some(self.token(kind, offset))
    }
}
