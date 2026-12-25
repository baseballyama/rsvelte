use super::{Body, NONE, Parsed, Parser};
use crate::language_service::scanner::{Dialect, TokenType};
use crate::language_service::tree::{NodeId, NodeType, ParseError};

/// `languageFacts.pageBoxDirectives`.
const PAGE_BOX_DIRECTIVES: [&str; 16] = [
    "@bottom-center",
    "@bottom-left",
    "@bottom-left-corner",
    "@bottom-right",
    "@bottom-right-corner",
    "@left-bottom",
    "@left-middle",
    "@left-top",
    "@right-bottom",
    "@right-middle",
    "@right-top",
    "@top-center",
    "@top-left",
    "@top-left-corner",
    "@top-right",
    "@top-right-corner",
];

impl Parser<'_> {
    pub(super) fn parse_import(&mut self) -> Parsed {
        match self.dialect {
            Dialect::Standard => {}
            Dialect::Scss => return self.scss_import(),
            Dialect::Less => return self.less_import(),
        }
        if !self.peek_keyword("@import") {
            return None;
        }
        let node = self.create(NodeType::Import);
        self.consume_token();
        if !self.add_uri_or_string(node) {
            return Some(self.finish_error(node, ParseError::UriOrStringExpected));
        }
        Some(self.complete_parse_import(node))
    }

    /// Adds the `url()` or the string at the parser to `node`.
    pub(super) fn add_uri_or_string(&mut self, node: NodeId) -> bool {
        let uri = self.parse_uri_literal();
        if self.add(node, uri) {
            return true;
        }
        let string = self.parse_string_literal();
        self.add(node, string)
    }

    pub(super) fn complete_parse_import(&mut self, node: NodeId) -> NodeId {
        if self.accept_ident("layer") && self.accept(TokenType::ParenthesisL) {
            let name = self.parse_layer_name();
            if !self.add(node, name) {
                return self.finish_resync(
                    node,
                    ParseError::IdentifierExpected,
                    &[TokenType::SemiColon],
                    NONE,
                );
            }
            if !self.accept(TokenType::ParenthesisR) {
                return self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    &[TokenType::ParenthesisR],
                    NONE,
                );
            }
        }
        if self.accept_ident("supports") && self.accept(TokenType::ParenthesisL) {
            let condition = self
                .try_to_parse_declaration(None)
                .or_else(|| Some(self.parse_supports_condition()));
            self.add(node, condition);
            if !self.accept(TokenType::ParenthesisR) {
                return self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    &[TokenType::ParenthesisR],
                    NONE,
                );
            }
        }
        if !self.peek(TokenType::SemiColon) && !self.peek(TokenType::Eof) {
            let list = self.parse_media_query_list();
            self.tree.set(node, Some(list), None);
        }
        self.finish(node)
    }

    pub(super) fn parse_namespace(&mut self) -> Parsed {
        if !self.peek_keyword("@namespace") {
            return None;
        }
        let node = self.create(NodeType::Namespace);
        self.consume_token();
        let uri = self.parse_uri_literal();
        if !self.add(node, uri) {
            let prefix = self.parse_ident();
            self.add(node, prefix);
            let uri = self.parse_uri_literal();
            if !self.add(node, uri) {
                let string = self.parse_string_literal();
                if !self.add(node, string) {
                    return Some(self.finish_resync(
                        node,
                        ParseError::UriExpected,
                        &[TokenType::SemiColon],
                        NONE,
                    ));
                }
            }
        }
        if !self.accept(TokenType::SemiColon) {
            return Some(self.finish_error(node, ParseError::SemiColonExpected));
        }
        Some(self.finish(node))
    }

    pub(super) fn parse_font_face(&mut self) -> Parsed {
        if !self.peek_keyword("@font-face") {
            return None;
        }
        let node = self.create(NodeType::FontFace);
        self.consume_token();
        Some(self.parse_body(node, Body::RuleSet))
    }

    pub(super) fn parse_view_port(&mut self) -> Parsed {
        if !self.peek_keyword("@-ms-viewport")
            && !self.peek_keyword("@-o-viewport")
            && !self.peek_keyword("@viewport")
        {
            return None;
        }
        let node = self.create(NodeType::ViewPort);
        self.consume_token();
        Some(self.parse_body(node, Body::RuleSet))
    }

    pub(super) fn parse_keyframe(&mut self) -> Parsed {
        let keyframes = self.peek(TokenType::AtKeyword) && {
            let text = self.text().to_ascii_lowercase();
            let name = ["@-webkit-", "@-ms-", "@-moz-", "@-o-"]
                .iter()
                .find_map(|prefix| text.strip_prefix(prefix))
                .or_else(|| text.strip_prefix('@'));
            name == Some("keyframes")
        };
        if !keyframes {
            return None;
        }
        let node = self.create(NodeType::Keyframe);
        let keyword = self.create(NodeType::Undefined);
        self.consume_token();
        let keyword = self.finish(keyword);
        // Upstream's test for `@-ms-keyframes` reads the text before the parse sets it, so it
        // never marks `UnknownKeyword`.
        self.tree.set(node, Some(keyword), Some(0));
        let identifier = self.parse_keyframe_ident();
        if !self.tree.set(node, identifier, Some(0)) {
            return Some(self.finish_resync(
                node,
                ParseError::IdentifierExpected,
                &[TokenType::CurlyR],
                NONE,
            ));
        }
        Some(self.parse_body(node, Body::KeyframeSelector))
    }

    fn parse_keyframe_ident(&mut self) -> Parsed {
        if self.dialect == Dialect::Less {
            return self
                .parse_ident()
                .or_else(|| self.less_variable(false, false));
        }
        self.parse_ident()
    }

    pub(super) fn parse_keyframe_selector(&mut self) -> Parsed {
        match self.dialect {
            Dialect::Standard => {}
            Dialect::Scss => return self.scss_keyframe_selector(),
            Dialect::Less => {
                if let Some(mixin) = self.less_detached_rule_set_mixin() {
                    return Some(mixin);
                }
            }
        }
        let node = self.create(NodeType::KeyframeSelector);
        let mut content = false;
        let identifier = self.parse_ident();
        if self.add(node, identifier) {
            content = true;
        }
        if self.accept(TokenType::Percentage) {
            content = true;
        }
        if !content {
            return None;
        }
        while self.accept(TokenType::Comma) {
            content = false;
            let identifier = self.parse_ident();
            if self.add(node, identifier) {
                content = true;
            }
            if self.accept(TokenType::Percentage) {
                content = true;
            }
            if !content {
                return Some(self.finish_error(node, ParseError::PercentageExpected));
            }
        }
        Some(self.parse_body(node, Body::RuleSet))
    }

    pub(super) fn try_parse_keyframe_selector(&mut self) -> Parsed {
        let node = self.create(NodeType::KeyframeSelector);
        let mark = self.mark();
        let mut content = false;
        let identifier = self.parse_ident();
        if self.add(node, identifier) {
            content = true;
        }
        if self.accept(TokenType::Percentage) {
            content = true;
        }
        if !content {
            return None;
        }
        while self.accept(TokenType::Comma) {
            content = false;
            let identifier = self.parse_ident();
            if self.add(node, identifier) {
                content = true;
            }
            if self.accept(TokenType::Percentage) {
                content = true;
            }
            if !content {
                self.restore_at_mark(mark);
                return None;
            }
        }
        if !self.peek(TokenType::CurlyL) {
            self.restore_at_mark(mark);
            return None;
        }
        Some(self.parse_body(node, Body::RuleSet))
    }

    pub(super) fn parse_property_at_rule(&mut self) -> Parsed {
        if !self.peek_keyword("@property") {
            return None;
        }
        let node = self.create(NodeType::PropertyAtRule);
        self.consume_token();
        let custom = self.peek(TokenType::Ident) && self.text().starts_with("--");
        let name = if custom { self.parse_ident() } else { None };
        if !self.tree.set(node, name, None) {
            return Some(self.finish_error(node, ParseError::IdentifierExpected));
        }
        Some(self.parse_body(node, Body::Declaration))
    }

    pub(super) fn parse_starting_style_at_rule(&mut self, nested: bool) -> Parsed {
        if !self.peek_keyword("@starting-style") {
            return None;
        }
        let node = self.create(NodeType::StartingStyleAtRule);
        self.consume_token();
        Some(self.parse_body(node, Body::StartingStyle(nested)))
    }

    pub(super) fn parse_layer(&mut self, nested: bool) -> Parsed {
        if !self.peek_keyword("@layer") {
            return None;
        }
        let node = self.create(NodeType::Layer);
        self.consume_token();
        let names = self.parse_layer_name_list();
        self.tree.set(node, names, None);
        let single = names.is_none_or(|names| self.tree.get(names).children.len() == 1);
        if single && self.peek(TokenType::CurlyL) {
            return Some(self.parse_body(node, Body::Layer(nested)));
        }
        if !self.accept(TokenType::SemiColon) {
            return Some(self.finish_error(node, ParseError::SemiColonExpected));
        }
        Some(self.finish(node))
    }

    fn parse_layer_name_list(&mut self) -> Parsed {
        let node = self.create(NodeType::LayerNameList);
        let name = self.parse_layer_name();
        if !self.add(node, name) {
            return None;
        }
        while self.accept(TokenType::Comma) {
            let name = self.parse_layer_name();
            if !self.add(node, name) {
                return Some(self.finish_error(node, ParseError::IdentifierExpected));
            }
        }
        Some(self.finish(node))
    }

    pub(super) fn parse_layer_name(&mut self) -> Parsed {
        let node = self.create(NodeType::LayerName);
        let identifier = self.parse_ident();
        if !self.add(node, identifier) {
            return None;
        }
        while !self.has_whitespace() && self.accept_delim(".") {
            if self.has_whitespace() {
                return Some(self.finish_error(node, ParseError::IdentifierExpected));
            }
            let identifier = self.parse_ident();
            if !self.add(node, identifier) {
                return Some(self.finish_error(node, ParseError::IdentifierExpected));
            }
        }
        Some(self.finish(node))
    }

    pub(super) fn parse_supports(&mut self, nested: bool) -> Parsed {
        if !self.peek_keyword("@supports") {
            return None;
        }
        let node = self.create(NodeType::Supports);
        self.consume_token();
        let condition = self.parse_supports_condition();
        self.add(node, Some(condition));
        Some(self.parse_body(node, Body::Supports(nested)))
    }

    pub(super) fn parse_media(&mut self, nested: bool) -> Parsed {
        if !self.peek_keyword("@media") {
            return None;
        }
        let node = self.create(NodeType::Media);
        self.consume_token();
        let list = self.parse_media_query_list();
        if !self.add(node, Some(list)) {
            return Some(self.finish_error(node, ParseError::MediaQueryExpected));
        }
        Some(self.parse_body(node, Body::Media(nested)))
    }

    pub(super) fn parse_scope(&mut self) -> Parsed {
        if !self.peek_keyword("@scope") {
            return None;
        }
        let node = self.create(NodeType::Scope);
        self.consume_token();
        let limits = self.parse_scope_limits();
        self.add(node, Some(limits));
        Some(self.parse_body(node, Body::Scope))
    }

    fn parse_scope_limits(&mut self) -> NodeId {
        let node = self.create(NodeType::Scope);
        if self.accept(TokenType::ParenthesisL) {
            let start = self.parse_scope_selector_list();
            if !self.tree.set(node, start, None) {
                return self.finish_resync(
                    node,
                    ParseError::SelectorExpected,
                    NONE,
                    &[TokenType::ParenthesisR],
                );
            }
            if !self.accept(TokenType::ParenthesisR) {
                return self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    NONE,
                    &[TokenType::CurlyL],
                );
            }
        }
        if self.accept_ident("to") {
            if !self.accept(TokenType::ParenthesisL) {
                return self.finish_resync(
                    node,
                    ParseError::LeftParenthesisExpected,
                    NONE,
                    &[TokenType::CurlyL],
                );
            }
            let end = self.parse_scope_selector_list();
            if !self.tree.set(node, end, None) {
                return self.finish_resync(
                    node,
                    ParseError::SelectorExpected,
                    NONE,
                    &[TokenType::ParenthesisR],
                );
            }
            if !self.accept(TokenType::ParenthesisR) {
                return self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    NONE,
                    &[TokenType::CurlyL],
                );
            }
        }
        self.finish(node)
    }

    fn parse_scope_selector_list(&mut self) -> Parsed {
        let selectors = self.create(NodeType::SelectorList);
        let first = self.parse_selector(true);
        if !self.add(selectors, first) {
            return None;
        }
        while self.accept(TokenType::Comma) {
            let next = self.parse_selector(true);
            if !self.add(selectors, next) {
                break;
            }
        }
        Some(self.finish(selectors))
    }

    pub(super) fn parse_page(&mut self) -> Parsed {
        if !self.peek_keyword("@page") {
            return None;
        }
        let node = self.create(NodeType::Page);
        self.consume_token();
        let selector = self.parse_page_selector();
        if self.add(node, selector) {
            while self.accept(TokenType::Comma) {
                let selector = self.parse_page_selector();
                if !self.add(node, selector) {
                    return Some(self.finish_error(node, ParseError::IdentifierExpected));
                }
            }
        }
        Some(self.parse_body(node, Body::Page))
    }

    pub(super) fn parse_page_margin_box(&mut self) -> Parsed {
        if !self.peek(TokenType::AtKeyword) {
            return None;
        }
        let node = self.create(NodeType::PageBoxMarginBox);
        if !self.accept_one_keyword(&PAGE_BOX_DIRECTIVES) {
            self.mark_error_resync(node, ParseError::UnknownAtRule, NONE, &[TokenType::CurlyL]);
        }
        Some(self.parse_body(node, Body::RuleSet))
    }

    fn parse_page_selector(&mut self) -> Parsed {
        if !self.peek(TokenType::Ident) && !self.peek(TokenType::Colon) {
            return None;
        }
        let node = self.create(NodeType::Undefined);
        let identifier = self.parse_ident();
        self.add(node, identifier);
        if self.accept(TokenType::Colon) {
            let identifier = self.parse_ident();
            if !self.add(node, identifier) {
                return Some(self.finish_error(node, ParseError::IdentifierExpected));
            }
        }
        Some(self.finish(node))
    }

    pub(super) fn parse_document(&mut self) -> Parsed {
        if !self.peek_keyword("@-moz-document") {
            return None;
        }
        let node = self.create(NodeType::Document);
        self.consume_token();
        self.resync(NONE, &[TokenType::CurlyL]);
        Some(self.parse_body(node, Body::Statement))
    }

    pub(super) fn parse_container(&mut self, nested: bool) -> Parsed {
        if !self.peek_keyword("@container") {
            return None;
        }
        let node = self.create(NodeType::Container);
        self.consume_token();
        let name = self.parse_ident();
        self.add(node, name);
        let query = self.parse_container_query();
        if self.add(node, Some(query)) {
            while self.accept(TokenType::Comma) {
                if self.peek(TokenType::CurlyL) {
                    break;
                }
                let name = self.parse_ident();
                self.add(node, name);
                let query = self.parse_container_query();
                self.add(node, Some(query));
            }
        }
        Some(self.parse_body(node, Body::Container(nested)))
    }

    pub(super) fn parse_unknown_at_rule(&mut self) -> Parsed {
        if !self.peek(TokenType::AtKeyword) {
            return None;
        }
        let node = self.create(NodeType::UnknownAtRule);
        let name = self.create(NodeType::Undefined);
        let name = if self.accept(TokenType::AtKeyword) {
            self.finish(name)
        } else {
            name
        };
        self.add(node, Some(name));
        let (mut curly_l, mut curly, mut parens, mut brackets) = (0, 0_i32, 0_i32, 0_i32);
        loop {
            match self.token.kind {
                TokenType::SemiColon if curly == 0 && parens == 0 && brackets == 0 => break,
                TokenType::Eof => {
                    let error = if curly > 0 {
                        ParseError::RightCurlyExpected
                    } else if brackets > 0 {
                        ParseError::RightSquareBracketExpected
                    } else if parens > 0 {
                        ParseError::RightParenthesisExpected
                    } else {
                        return Some(self.finish(node));
                    };
                    return Some(self.finish_error(node, error));
                }
                TokenType::CurlyL => {
                    curly_l += 1;
                    curly += 1;
                }
                TokenType::CurlyR => {
                    curly -= 1;
                    if curly_l > 0 && curly == 0 {
                        self.consume_token();
                        if brackets > 0 {
                            return Some(
                                self.finish_error(node, ParseError::RightSquareBracketExpected),
                            );
                        }
                        if parens > 0 {
                            return Some(
                                self.finish_error(node, ParseError::RightParenthesisExpected),
                            );
                        }
                        break;
                    }
                    if curly < 0 {
                        if parens == 0 && brackets == 0 {
                            break;
                        }
                        return Some(self.finish_error(node, ParseError::LeftCurlyExpected));
                    }
                }
                TokenType::ParenthesisL => parens += 1,
                TokenType::ParenthesisR => {
                    parens -= 1;
                    if parens < 0 {
                        return Some(self.finish_error(node, ParseError::LeftParenthesisExpected));
                    }
                }
                TokenType::BracketL => brackets += 1,
                TokenType::BracketR => {
                    brackets -= 1;
                    if brackets < 0 {
                        return Some(
                            self.finish_error(node, ParseError::LeftSquareBracketExpected),
                        );
                    }
                }
                _ => {}
            }
            self.consume_token();
        }
        Some(node)
    }
}
