//! The component's markup while the parser reads it, before its JavaScript joins it.

use rsvelte_kernel::performance::buffer_pool;
use rsvelte_kernel::source::positions::Span;
use rsvelte_kernel::source::tokens::Tokens;
use rsvelte_typescript_tree::{SyntaxError, Tree};

use super::Recording;
use crate::syntax_tree::{
    Attribute, Component, EachAssertion, ImplicitlyClosed, Part, Range, Script, Style,
    TemplateNode, TemplateNodeIdentifier, TokenType,
};

const ESTIMATED_BYTES_PER_TOKEN: usize = 4;
const INITIAL_TOKEN_CAPACITY_LIMIT: usize = 8192;

/// The component without its JavaScript, while the parser fills the arena.
pub(super) struct Template {
    pub(super) nodes: Vec<TemplateNode>,
    pub(super) children: Vec<TemplateNodeIdentifier>,
    pub(super) attributes: Vec<Attribute>,
    pub(super) parts: Vec<Part>,
    pub(super) modifiers: Vec<Span>,
    pub(super) debug_identifiers: Vec<rsvelte_typescript_tree::ExpressionIdentifier>,
    pub(super) tag_comments: Vec<Span>,
    pub(super) implicitly_closed: Vec<ImplicitlyClosed>,
    pub(super) left_open: Vec<TemplateNodeIdentifier>,
    pub(super) each_assertions: Vec<EachAssertion>,
    pub(super) root: Range,
    pub(super) module: Option<Script>,
    pub(super) instance: Option<Script>,
    pub(super) style: Option<Style>,
    pub(super) script_typescript_errors: Vec<SyntaxError>,
    pub(super) tokens: Tokens<TokenType>,
}

impl Template {
    pub(super) fn new(source_len: usize, recording: Recording) -> Self {
        let tokens = if recording == Recording::None {
            0
        } else {
            (source_len / ESTIMATED_BYTES_PER_TOKEN).min(INITIAL_TOKEN_CAPACITY_LIMIT)
        };
        Self {
            nodes: buffer_pool::take_keyed::<Component, _>(),
            children: buffer_pool::take_keyed::<Component, _>(),
            attributes: buffer_pool::take_keyed::<Component, _>(),
            parts: buffer_pool::take_keyed::<Component, _>(),
            modifiers: buffer_pool::take_keyed::<Component, _>(),
            debug_identifiers: buffer_pool::take_keyed::<Component, _>(),
            // Rare, so it starts without an allocation instead of from the pool.
            tag_comments: Vec::new(),
            implicitly_closed: Vec::new(),
            left_open: Vec::new(),
            each_assertions: Vec::new(),
            root: Range::default(),
            module: None,
            instance: None,
            style: None,
            script_typescript_errors: Vec::new(),
            // Long text regions need few tokens even when the source is large.
            tokens: Tokens::with_capacity(tokens),
        }
    }

    pub(super) fn into_component(mut self, javascript: Tree, typescript: bool) -> Component {
        Component {
            javascript,
            typescript,
            nodes: std::mem::take(&mut self.nodes),
            children: std::mem::take(&mut self.children),
            attributes: std::mem::take(&mut self.attributes),
            parts: std::mem::take(&mut self.parts),
            modifiers: std::mem::take(&mut self.modifiers),
            debug_identifiers: std::mem::take(&mut self.debug_identifiers),
            tag_comments: std::mem::take(&mut self.tag_comments),
            implicitly_closed: std::mem::take(&mut self.implicitly_closed),
            left_open: std::mem::take(&mut self.left_open),
            each_assertions: std::mem::take(&mut self.each_assertions),
            root: self.root,
            module: self.module.take(),
            instance: self.instance.take(),
            style: self.style.take(),
            script_typescript_errors: std::mem::take(&mut self.script_typescript_errors),
            tokens: std::mem::take(&mut self.tokens),
        }
    }
}

/// A component that does not parse gives its buffers back, as a parsed one does when dropped.
impl Drop for Template {
    fn drop(&mut self) {
        buffer_pool::give_keyed::<Component, _>(std::mem::take(&mut self.nodes));
        buffer_pool::give_keyed::<Component, _>(std::mem::take(&mut self.children));
        buffer_pool::give_keyed::<Component, _>(std::mem::take(&mut self.attributes));
        buffer_pool::give_keyed::<Component, _>(std::mem::take(&mut self.parts));
        buffer_pool::give_keyed::<Component, _>(std::mem::take(&mut self.modifiers));
        buffer_pool::give_keyed::<Component, _>(std::mem::take(&mut self.debug_identifiers));
    }
}
