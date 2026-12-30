mod customizable_select;
mod element_children;
mod input_defaults;
mod regular_element;
mod select_value;

use rsvelte_svelte_semantic::analyze::cannot_be_set_statically;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    AttributeValue, CompilerNodeIdentifier, ElementKind, NodeKind,
};

use super::ClientCompilationContext;
use crate::lower::attributes::event_attribute;

impl ClientCompilationContext<'_, '_> {
    /// Upstream `is_html` of an element: it stands in the DOM's html and is no `<svg>`, so its tag
    /// and attribute names are lowercased.
    pub(super) fn is_markup(&self, identifier: CompilerNodeIdentifier) -> bool {
        let NodeKind::Element(el) = &self.compiler_syntax_tree.node(identifier).kind else {
            return false;
        };
        !self.has_custom_renderer()
            && self.plan.namespace(identifier) == crate::render_plan::Namespace::Html
            && el.name.text(self.source_text) != "svg"
    }

    pub(super) fn is_static_element(&self, identifier: CompilerNodeIdentifier) -> bool {
        let NodeKind::Element(el) = &self.compiler_syntax_tree.node(identifier).kind else {
            return false;
        };
        if el.kind != ElementKind::Regular || self.an.dynamic[identifier] {
            return false;
        }
        if self
            .compiler_syntax_tree
            .is_custom_element(el, self.source_text)
        {
            return false;
        }
        let tag = el.name.text(self.source_text);
        for a in self.compiler_syntax_tree.attributes(el.attributes) {
            let n = a.name.text(self.source_text);
            if event_attribute(self.source_text, a).is_some()
                || cannot_be_set_statically(n)
                || n == "dir"
            {
                return false;
            }
            if matches!(tag, "input" | "textarea" | "select") && matches!(n, "value" | "checked") {
                return false;
            }
            if tag == "option" && n == "value" {
                return false;
            }
            if !matches!(a.value, AttributeValue::Boolean | AttributeValue::Static(_)) {
                return false;
            }
        }
        true
    }
}
