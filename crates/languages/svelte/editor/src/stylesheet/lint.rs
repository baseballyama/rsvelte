//! The lint warnings the official Svelte language server's CSS part reports in a style sheet.
//!
//! These are `vscode-css-languageservice`'s `LintVisitor`, with the rules its default settings
//! report. Its `hexColorLength` never fires: the parser rejects such a color first.

use std::collections::HashMap;

use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_syntax::language_service::tree::NodeType;

use super::facts;
use super::nodes::{Kind, NodeId, Nodes};

#[cfg(test)]
mod tests;

/// Each lint finding in the sheet of `nodes`, in the order the language service reports them.
pub(crate) fn lint(nodes: &Nodes, text: &str) -> Vec<Diagnostic> {
    let mut lint = Lint {
        nodes,
        text,
        found: Vec::new(),
        keyframes: Vec::new(),
    };
    for id in nodes.walk() {
        match nodes.get(id).kind {
            Kind::UnknownAtRule => lint.unknown_at_rule(id),
            Kind::Keyframe => lint.keyframe(id),
            Kind::AtRule(NodeType::FontFace) => lint.font_face(id),
            Kind::RuleSet => lint.rule_set(id),
            _ => {}
        }
    }
    lint.validate_keyframes();
    lint.found
}

struct Lint<'a> {
    nodes: &'a Nodes,
    text: &'a str,
    found: Vec<Diagnostic>,
    /// Each `@keyframes` rule's name, keyword and keyword's span.
    keyframes: Vec<(&'a str, &'a str, Span)>,
}

impl<'a> Lint<'a> {
    fn span(&self, id: NodeId) -> Option<Span> {
        self.nodes.get(id).span
    }

    fn text_of(&self, id: NodeId) -> &'a str {
        self.span(id).map_or("", |span| span.text(self.text))
    }

    fn children(&self, id: NodeId) -> &'a [NodeId] {
        &self.nodes.get(id).children
    }

    fn child(&self, id: NodeId, kind: Kind) -> Option<NodeId> {
        (self.children(id).iter())
            .copied()
            .find(|&child| self.nodes.get(child).kind == kind)
    }

    fn report(&mut self, id: NodeId, code: &'static str, message: String) {
        if let Some(span) = self.span(id) {
            self.found.push(Diagnostic::warning(code, message, span));
        }
    }

    fn unknown_at_rule(&mut self, id: NodeId) {
        let Some(&name) = self.children(id).first() else {
            return;
        };
        let text = self.text_of(name);
        if facts::at_rule(text).is_none() {
            let message = format!("Unknown at rule {text}");
            self.report(name, "unknownAtRules", message);
        }
    }

    fn keyframe(&mut self, id: NodeId) {
        let Some(keyword) = self.child(id, Kind::Node) else {
            return;
        };
        let Some(span) = self.span(keyword) else {
            return;
        };
        // The name goes before the keyword; in Less it can be a variable.
        let name = (self.children(id).first())
            .filter(|&&name| name != keyword)
            .map_or("", |&name| self.text_of(name));
        self.keyframes.push((name, self.text_of(keyword), span));
    }

    /// A vendor's `@keyframes` without the standard one of its name.
    fn validate_keyframes(&mut self) {
        let mut by_name: HashMap<&str, Vec<(&str, Span)>> = HashMap::new();
        let mut order = Vec::new();
        for &(name, keyword, span) in &self.keyframes {
            by_name.entry(name).or_insert_with(|| {
                order.push(name);
                Vec::new()
            });
            by_name
                .get_mut(name)
                .expect("inserted")
                .push((keyword, span));
        }
        for name in order {
            let rules = &by_name[name];
            if rules.iter().any(|&(keyword, _)| keyword == "@keyframes") {
                continue;
            }
            for &(_, span) in rules {
                self.found.push(Diagnostic::warning(
                    "vendorPrefix",
                    "Always define standard rule '@keyframes' when defining keyframes.",
                    span,
                ));
            }
        }
    }

    fn font_face(&mut self, id: NodeId) {
        let Some(declarations) = self.child(id, Kind::Declarations) else {
            return;
        };
        let (mut source, mut family) = (false, false);
        for &child in self.children(declarations) {
            let Some(name) = self.declared(child) else {
                return;
            };
            let name = name.to_ascii_lowercase();
            source |= name == "src";
            family |= name == "font-family";
        }
        if !source || !family {
            let message = "@font-face rule must define 'src' and 'font-family' properties";
            self.report(id, "fontFaceProperties", message.to_owned());
        }
    }

    /// The property `id` declares, where it is a declaration with a value.
    fn declared(&self, id: NodeId) -> Option<&'a str> {
        if !matches!(self.nodes.get(id).kind, Kind::Declaration { .. }) {
            return None;
        }
        self.child(id, Kind::Expression)?;
        let property = self.child(id, Kind::Property)?;
        // An SCSS or Less interpolation in the name makes it no CSS declaration.
        let identifier = *self.children(property).first()?;
        if !self.children(identifier).is_empty() {
            return None;
        }
        // The language service's parser reads no declaration without a property.
        Some(self.text_of(property)).filter(|name| !name.is_empty())
    }

    fn rule_set(&mut self, id: NodeId) {
        let (Some(selectors), Some(declarations)) = (
            self.child(id, Kind::List),
            self.child(id, Kind::Declarations),
        ) else {
            return;
        };
        if self.children(declarations).is_empty() {
            let message = "Do not use empty rulesets".to_owned();
            self.report(selectors, "emptyRules", message);
        }
        let table: Vec<(String, NodeId)> = (self.children(declarations).iter())
            .filter(|&&child| matches!(self.nodes.get(child).kind, Kind::Declaration { .. }))
            .filter_map(|&child| {
                let property = self.child(child, Kind::Property)?;
                Some((trimmed(self.text_of(property)).to_ascii_lowercase(), child))
            })
            .collect();
        self.ignored_due_to_display(&table);
        if self.text_of(selectors) != ":export" {
            self.properties(id, &table);
        }
    }

    /// Unknown properties, and a vendor's property without its standard one beside it.
    fn properties(&mut self, rule: NodeId, table: &[(String, NodeId)]) {
        // Each property without its vendor prefix, with the names and the vendors' nodes it has.
        let mut by_suffix: Vec<(&str, Vec<&str>, Vec<NodeId>)> = Vec::new();
        let mut suffixes: HashMap<&str, usize> = HashMap::new();
        let mut add = |suffix, name, node: Option<NodeId>| {
            let at = *suffixes.entry(suffix).or_insert_with(|| {
                by_suffix.push((suffix, Vec::new(), Vec::new()));
                by_suffix.len() - 1
            });
            by_suffix[at].1.push(name);
            by_suffix[at].2.extend(node);
        };
        let mut unknowns = false;
        for (name, declaration) in table {
            let (Some(written), Some(property)) = (
                self.declared(*declaration),
                self.child(*declaration, Kind::Property),
            ) else {
                unknowns = true;
                continue;
            };
            let written = trimmed(written);
            if let Some(rest) = name.strip_prefix('-') {
                if !rest.starts_with('-') {
                    // `getNonPrefixedPropertyName` keeps the case it is written in.
                    let suffix =
                        (written[1..].find('-')).map_or(written, |end| &written[end + 2..]);
                    add(suffix, name, Some(property));
                }
                continue;
            }
            let unhacked = name.strip_prefix(['*', '_']).unwrap_or(name);
            if facts::property(name).is_none() && facts::property(unhacked).is_none() {
                let message = format!("Unknown property: '{written}'");
                self.report(property, "unknownProperties", message);
            }
            add(unhacked, unhacked, None);
        }
        if unknowns {
            return;
        }
        let mut pseudo_elements = None;
        for (suffix, names, properties) in by_suffix {
            let standard =
                (facts::property(&suffix.to_ascii_lowercase())).is_some_and(|p| p.entry.standard());
            if !standard || names.contains(&suffix) {
                continue;
            }
            let pseudo_elements = pseudo_elements.get_or_insert_with(|| self.pseudo_elements(rule));
            for property in properties {
                let written = trimmed(self.text_of(property));
                let prefix = &written[..written.len().saturating_sub(suffix.len())];
                if pseudo_elements
                    .iter()
                    .any(|pseudo| pseudo.starts_with(prefix))
                {
                    continue;
                }
                let message =
                    format!("Also define the standard property '{suffix}' for compatibility");
                self.report(property, "vendorPrefix", message);
            }
        }
    }

    /// The names of the pseudo-classes and pseudo-elements in the selectors of `id` and the rules
    /// around it.
    fn pseudo_elements(&self, id: NodeId) -> Vec<&'a str> {
        let mut found = Vec::new();
        let rules = std::iter::successors(Some(id), |&id| self.nodes.get(id).parent);
        for rule in rules.filter(|&rule| self.nodes.get(rule).kind == Kind::RuleSet) {
            let Some(selectors) = self.child(rule, Kind::List) else {
                continue;
            };
            let mut stack = vec![selectors];
            while let Some(node) = stack.pop() {
                if self.nodes.get(node).kind == Kind::Pseudo
                    && let Some(&name) = self.children(node).first()
                {
                    found.push(self.text_of(name));
                }
                stack.extend(self.children(node));
            }
        }
        found
    }

    /// A `float` that `display: inline-block` ignores, and a `vertical-align` beside
    /// `display: block`.
    fn ignored_due_to_display(&mut self, table: &[(String, NodeId)]) {
        let displays = |value: &str| {
            (table.iter()).any(|(name, declaration)| {
                name == "display" && self.has_identifier(*declaration, value)
            })
        };
        let (inline_block, block) = (displays("inline-block"), displays("block"));
        for (name, declaration) in table {
            let value = self.child(*declaration, Kind::Expression);
            if inline_block && name == "float" && value.is_some_and(|v| self.text_of(v) != "none") {
                let message = "inline-block is ignored due to the float. If 'float' has a value \
                               other than 'none', the box is floated and 'display' is treated as \
                               'block'";
                let id = *declaration;
                self.report(id, "propertyIgnoredDueToDisplay", message.into());
            }
            if block && name == "vertical-align" {
                let message = "Property is ignored due to the display. With 'display: block', \
                               vertical-align should not be used.";
                let id = *declaration;
                self.report(id, "propertyIgnoredDueToDisplay", message.into());
            }
        }
    }

    /// Whether the value of `declaration` holds the identifier `value`.
    fn has_identifier(&self, declaration: NodeId, value: &str) -> bool {
        let Some(expression) = self.child(declaration, Kind::Expression) else {
            return false;
        };
        let mut stack = vec![expression];
        while let Some(node) = stack.pop() {
            if self.nodes.get(node).kind == Kind::Identifier && self.text_of(node) == value {
                return true;
            }
            stack.extend(self.children(node));
        }
        false
    }
}

/// A property's name without the `_` or `+` hacks at its end, as `Property.getName` reads it.
fn trimmed(name: &str) -> &str {
    name.trim_end_matches(['_', '+'])
}
