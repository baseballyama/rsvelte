use oxc_ast::ast::Expression;
use rsvelte_svelte_syntax::parse::is_void;
use rsvelte_svelte_syntax::syntax_tree::escape_markup;

use crate::lower::Builder;
use crate::lower::attributes::lowercase;

/// The HTML of one fragment, built while its nodes are visited (upstream `Template`).
#[derive(Default)]
pub(super) struct Template {
    arena: Vec<TplNode>,
    roots: Vec<usize>,
    stack: Vec<usize>,
    pub(super) needs_import_node: bool,
    /// Upstream `contains_script_tag`: the fragment must recreate its scripts so they run.
    pub(super) contains_script: bool,
}

enum TplNode {
    Element {
        name: String,
        /// Where the element starts in the source, which a development build records.
        start: u32,
        /// Upstream `is_markup`, which lowercases the attribute names.
        is_markup: bool,
        attributes: Vec<(String, Option<String>)>,
        children: Vec<usize>,
    },
    Text(String),
    Comment(Option<String>),
}

impl Template {
    fn add(&mut self, n: TplNode) -> usize {
        self.arena.push(n);
        let i = self.arena.len() - 1;
        match self.stack.last() {
            Some(&p) => match &mut self.arena[p] {
                TplNode::Element { children, .. } => children.push(i),
                _ => unreachable!("only elements are pushed on the stack"),
            },
            None => self.roots.push(i),
        }
        i
    }

    pub(super) fn push_element(&mut self, name: &str, start: u32, is_markup: bool) {
        self.contains_script |= name == "script";
        let i = self.add(TplNode::Element {
            is_markup,
            name: name.to_owned(),
            start,
            attributes: Vec::new(),
            children: Vec::new(),
        });
        self.stack.push(i);
    }

    pub(super) fn pop_element(&mut self) {
        self.stack.pop();
    }

    pub(super) fn push_text(&mut self, raw: String) {
        self.add(TplNode::Text(raw));
    }

    pub(super) fn push_comment(&mut self) {
        self.add(TplNode::Comment(None));
    }

    /// Like a JS object: setting an existing key keeps its position.
    pub(super) fn set_prop(&mut self, key: &str, value: Option<String>) {
        let top = *self
            .stack
            .last()
            .expect("attributes are set on an open element");
        let TplNode::Element { attributes, .. } = &mut self.arena[top] else {
            unreachable!("stack holds elements")
        };
        match attributes.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value,
            None => attributes.push((key.to_owned(), value)),
        }
    }

    pub(super) fn is_lone_comment(&self) -> bool {
        self.roots.len() == 1 && matches!(self.arena[self.roots[0]], TplNode::Comment(_))
    }

    /// Whether an element opens the fragment, which a development build locates after hydration.
    pub(super) fn has_root_element(&self) -> bool {
        (self.roots.iter()).any(|&r| matches!(self.arena[r], TplNode::Element { .. }))
    }

    /// Upstream `build_locations`: the `[line, column]` of each element, with its children's
    /// after it.
    pub(super) fn locations<'o>(
        &self,
        b: &Builder<'o>,
        locate: &impl Fn(u32) -> (u32, u32),
    ) -> Expression<'o> {
        self.locations_of(&self.roots, b, locate)
    }

    fn locations_of<'o>(
        &self,
        nodes: &[usize],
        b: &Builder<'o>,
        locate: &impl Fn(u32) -> (u32, u32),
    ) -> Expression<'o> {
        b.array(nodes.iter().filter_map(|&i| {
            let TplNode::Element {
                start, children, ..
            } = &self.arena[i]
            else {
                return None;
            };
            let (line, column) = locate(*start);
            let mut location = vec![b.number(f64::from(line)), b.number(f64::from(column))];
            if children
                .iter()
                .any(|&c| matches!(self.arena[c], TplNode::Element { .. }))
            {
                location.push(self.locations_of(children, b, locate));
            }
            Some(b.array(location))
        }))
    }

    pub(super) fn markup(&self) -> String {
        let mut out = String::new();
        for &r in &self.roots {
            self.stringify(r, &mut out);
        }
        out
    }

    fn stringify(&self, i: usize, out: &mut String) {
        match &self.arena[i] {
            TplNode::Text(raw) => out.push_str(raw),
            TplNode::Comment(Some(d)) => {
                out.push_str("<!--");
                out.push_str(d);
                out.push_str("-->");
            }
            TplNode::Comment(None) => out.push_str("<!>"),
            TplNode::Element {
                name,
                is_markup,
                attributes,
                children,
                ..
            } => {
                out.push('<');
                out.push_str(name);
                for (k, v) in attributes {
                    out.push(' ');
                    if *is_markup {
                        out.push_str(&lowercase(k));
                    } else {
                        out.push_str(k);
                    }
                    if let Some(v) = v {
                        out.push_str("=\"");
                        out.push_str(&escape_markup(v, true));
                        out.push('"');
                    }
                }
                if is_void(name) {
                    out.push_str("/>");
                } else {
                    out.push('>');
                    for &c in children {
                        self.stringify(c, out);
                    }
                    out.push_str("</");
                    out.push_str(name);
                    out.push('>');
                }
            }
        }
    }
}
