use rsvelte_kernel::output::edits::BorrowedEdits as Edits;
use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_semantic::matcher::{is_explicitly_global, is_global};
use rsvelte_stylesheet_syntax::properties::names_keyframes;
use rsvelte_stylesheet_syntax::syntax_tree::{
    Combinator, ComplexSelector, RelativeSelector, Rule, RuleKind, Simple, StyleSheet,
};

mod keyframes;
mod map;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderMode {
    Preserve,
    Minify,
    /// Preserved, and an empty rule is kept, as a development build shows it in devtools.
    Development,
}

#[must_use]
pub fn render(
    source: &str,
    sheet: &StyleSheet,
    used: &[bool],
    scoped: &[bool],
    hash: &str,
    mode: RenderMode,
) -> String {
    walked(source, sheet, used, scoped, hash, mode, false, |renderer| {
        renderer.edits.apply_in(source, sheet.content)
    })
}

/// The rendering and its source map (version 3) as JSON, which names the source by the file name
/// of `filename`, as `magic-string` names it.
#[must_use]
pub fn render_mapped(
    source: &str,
    sheet: &StyleSheet,
    used: &[bool],
    scoped: &[bool],
    hash: &str,
    mode: RenderMode,
    filename: &str,
) -> (String, String) {
    walked(
        source,
        sheet,
        used,
        scoped,
        hash,
        mode,
        true,
        |mut renderer| {
            let mut locations = renderer.locations.take().unwrap_or_default();
            locations.sort_unstable();
            locations.dedup();
            let edits = renderer.edits.sorted();
            let map = map::json(source, filename, edits, sheet.content, &locations);
            (renderer.edits.apply_in(source, sheet.content), map)
        },
    )
}

/// The `sourceMappingURL` of a source map, which Svelte appends to a stylesheet it injects.
#[must_use]
pub fn source_mapping_url(map: &str) -> String {
    map::url(map)
}

/// The renderer after Svelte's walk of `sheet`, given to `finish`; it marks the locations of a
/// source map when `mapped`.
#[expect(clippy::too_many_arguments, reason = "the inputs of one rendering")]
fn walked<T>(
    source: &str,
    sheet: &StyleSheet,
    used: &[bool],
    scoped: &[bool],
    hash: &str,
    mode: RenderMode,
    mapped: bool,
    finish: impl FnOnce(Renderer<'_>) -> T,
) -> T {
    let modifier_end = hash.len() + ".".len();
    let repeated_end = modifier_end + hash.len() + ":where(.)".len();
    let mut modifiers = String::with_capacity(repeated_end + hash.len() + "-".len());
    modifiers.push('.');
    modifiers.push_str(hash);
    modifiers.push_str(":where(.");
    modifiers.push_str(hash);
    modifiers.push(')');
    modifiers.push_str(hash);
    modifiers.push('-');
    let modifier = &modifiers[..modifier_end];
    let repeated = &modifiers[modifier_end..repeated_end];
    let prefix = &modifiers[repeated_end..];
    let mut renderer = Renderer {
        source,
        sheet,
        used,
        scoped,
        mode,
        modifier,
        repeated,
        keyframes: keyframes::Names::new(source, sheet, prefix),
        edits: Edits::default(),
        locations: mapped.then(Vec::new),
    };
    // Svelte's walk visits the stylesheet's comments as nodes too.
    for &comment in &sheet.comments {
        renderer.mark(comment);
    }
    for rule in &sheet.rules {
        renderer.rule(rule, false, false);
    }
    if mode == RenderMode::Minify {
        renderer.trim_before(sheet.content.end_offset);
    }
    finish(renderer)
}

struct Renderer<'a> {
    source: &'a str,
    sheet: &'a StyleSheet,
    used: &'a [bool],
    scoped: &'a [bool],
    mode: RenderMode,
    modifier: &'a str,
    repeated: &'a str,
    keyframes: keyframes::Names<'a>,
    edits: Edits<'a>,
    /// Where Svelte's walk marks `magic-string` locations: each node it visits starts and ends.
    locations: Option<Vec<u32>>,
}

impl Renderer<'_> {
    fn trim_before(&mut self, end: u32) {
        let index = self
            .sheet
            .whitespace
            .partition_point(|span| span.end_offset < end);
        if let Some(&span) = self
            .sheet
            .whitespace
            .get(index)
            .filter(|span| span.end_offset == end)
        {
            self.edits.replace(span, "");
        }
    }

    fn minify_declaration(
        &mut self,
        declaration: &rsvelte_stylesheet_syntax::syntax_tree::Declaration,
    ) {
        let property = declaration.property.text(self.source);
        if names_keyframes(property) {
            return;
        }
        self.trim_before(declaration.span.start_offset);
        if !property.starts_with("--") {
            let start = declaration.property.end_offset + 1;
            let index = self
                .sheet
                .whitespace
                .partition_point(|span| span.start_offset < start);
            if let Some(&span) = self
                .sheet
                .whitespace
                .get(index)
                .filter(|span| span.start_offset == start)
            {
                self.edits.replace(span, "");
            }
        }
    }

    fn used(&self, selector: &ComplexSelector) -> bool {
        self.used[selector.id as usize] || selector.parts.iter().all(|p| is_global(self.source, p))
    }

    /// Whether a rule is a `:global { ... }` block, whose body Svelte leaves unscoped.
    fn global_block(&self, selectors: &[ComplexSelector]) -> bool {
        selectors.iter().any(|s| s.opens_global_block(self.source))
    }

    fn empty(&self, rule: &Rule, global: bool) -> bool {
        // Svelte keeps a `:global` block whose body holds anything, and judges what it holds.
        if let RuleKind::Style { selectors, .. } = &rule.kind
            && self.global_block(selectors)
        {
            return rule.declarations.is_empty() && rule.children.is_empty();
        }
        rule.declarations.is_empty()
            && rule.children.iter().all(|child| match &child.kind {
                RuleKind::At { block, .. } => {
                    block.is_some() && child.declarations.is_empty() && child.children.is_empty()
                }
                RuleKind::Keyframe { .. } => false,
                RuleKind::Style { selectors, .. } => {
                    let child_global = global || self.global_block(selectors);
                    (!child_global && !selectors.iter().any(|s| self.used(s)))
                        || self.empty(child, child_global)
                }
            })
    }

    fn comment(&mut self, span: Span, open: &'static str) {
        self.edits.insert(span.start_offset, open);
        self.edits.insert(span.end_offset, "*/");
        let first = self
            .sheet
            .comments
            .partition_point(|c| c.end_offset <= span.start_offset);
        for comment in &self.sheet.comments[first..] {
            if comment.start_offset >= span.end_offset {
                break;
            }
            self.edits.insert(comment.end_offset - 1, "\\");
        }
        let first = self
            .sheet
            .comment_closers
            .partition_point(|c| c.end_offset <= span.start_offset);
        for comment in &self.sheet.comment_closers[first..] {
            if comment.start_offset >= span.end_offset {
                break;
            }
            self.edits.insert(comment.start_offset, "\\");
        }
    }

    fn mark(&mut self, span: Span) {
        if let Some(locations) = &mut self.locations {
            locations.extend([span.start_offset, span.end_offset]);
        }
    }

    /// A selector list as Svelte's walk visits it: the list, each selector, each compound, its
    /// combinator and its simple selectors, and the lists of the pseudo-classes it scopes.
    fn mark_selectors(&mut self, selectors: &[ComplexSelector]) {
        let (Some(first), Some(last)) = (selectors.first(), selectors.last()) else {
            return;
        };
        if self.locations.is_none() {
            return;
        }
        self.mark(Span::new(first.span.start_offset, last.span.end_offset));
        for selector in selectors {
            self.mark(selector.span);
            for relative in &selector.parts {
                self.mark(relative.span);
                if let Some(combinator) = relative.combinator {
                    let start = relative.span.start_offset;
                    let end = match combinator {
                        Combinator::Descendant => relative.simple.first().span().start_offset,
                        Combinator::Column => start + 2,
                        _ => start + 1,
                    };
                    self.mark(Span::new(start, end));
                }
                for simple in &relative.simple {
                    self.mark(simple.span());
                    if let Simple::PseudoClass {
                        name, selectors, ..
                    } = simple
                        && matches!(name.text(self.source), "is" | "where" | "has" | "not")
                    {
                        self.mark_selectors(selectors);
                    }
                }
            }
        }
    }

    /// A declaration as Svelte's parser ends it: at the `;` or `}` after its value.
    fn mark_declaration(
        &mut self,
        declaration: &rsvelte_stylesheet_syntax::syntax_tree::Declaration,
    ) {
        if self.locations.is_none() {
            return;
        }
        let bytes = self.source.as_bytes();
        let mut end = declaration.span.end_offset as usize;
        while end < bytes.len() {
            if bytes[end].is_ascii_whitespace() {
                end += 1;
            } else if bytes[end..].starts_with(b"/*") {
                end = self.source[end + 2..]
                    .find("*/")
                    .map_or(bytes.len(), |close| end + 2 + close + 2);
            } else {
                break;
            }
        }
        self.mark(Span::new(declaration.span.start_offset, end as u32));
    }

    fn rule(&mut self, rule: &Rule, global: bool, inherited_bump: bool) {
        let mut child_global = global;
        let mut child_bump = inherited_bump;
        self.mark(rule.span);
        match &rule.kind {
            RuleKind::Style { selectors, block } => {
                if self.mode == RenderMode::Minify {
                    self.trim_before(rule.span.start_offset);
                }
                let global_block = self.global_block(selectors);
                child_global |= global_block;
                if self.mode != RenderMode::Development && self.empty(rule, child_global) {
                    if self.mode == RenderMode::Minify {
                        self.edits.replace(rule.span, "");
                    } else {
                        self.comment(rule.span, "/* (empty) ");
                    }
                    return;
                }
                if !global && !selectors.iter().any(|s| self.used(s)) {
                    if self.mode == RenderMode::Minify {
                        self.edits.replace(rule.span, "");
                    } else {
                        self.comment(rule.span, "/* (unused) ");
                    }
                    return;
                }
                if self.mode == RenderMode::Minify {
                    self.trim_before(block.end_offset - 1);
                }
                let bare_global = global_block
                    && selectors.len() == 1
                    && selectors[0].parts.len() == 1
                    && selectors[0].parts[0].simple.len() == 1;
                // Svelte's walk leaves a bare `:global` block's selector unvisited.
                if !bare_global {
                    self.mark_selectors(selectors);
                }
                self.mark(*block);
                if !bare_global {
                    for selector in selectors {
                        if self.mode != RenderMode::Minify || global || self.used(selector) {
                            self.strip_globals(selector, !global);
                        }
                    }
                }
                if bare_global && self.mode == RenderMode::Minify {
                    self.edits.replace(
                        Span::new(rule.span.start_offset, block.start_offset + 1),
                        "",
                    );
                    self.edits
                        .replace(Span::new(block.end_offset - 1, block.end_offset), "");
                } else if bare_global {
                    self.comment(
                        Span::new(rule.span.start_offset, block.start_offset + 1),
                        "/* ",
                    );
                    self.comment(Span::new(block.end_offset - 1, block.end_offset), "/*");
                } else if !global {
                    self.arguments(selectors, inherited_bump, true);
                    // A selector that scopes something bumps the rules inside, even an unused one.
                    child_bump |= selectors
                        .iter()
                        .any(|s| !s.parts.iter().all(|part| is_global(self.source, part)));
                }
            }
            RuleKind::At {
                prelude,
                keyframes: true,
                ..
            } => {
                self.keyframes.rename(*prelude, global, &mut self.edits);
                return;
            }
            RuleKind::At { block, .. } => {
                if let Some(block) = block {
                    self.mark(*block);
                }
            }
            RuleKind::Keyframe { .. } => {}
        }
        for declaration in &rule.declarations {
            self.mark_declaration(declaration);
            self.keyframes.declaration(declaration, &mut self.edits);
            if self.mode == RenderMode::Minify {
                self.minify_declaration(declaration);
            }
        }
        for child in &rule.children {
            self.rule(child, child_global, child_bump);
        }
    }

    /// `prune`: whether unused arguments are taken out, and with them their `:global`s.
    fn strip_globals(&mut self, selector: &ComplexSelector, prune: bool) {
        for (index, relative) in selector.parts.iter().enumerate() {
            for simple in &relative.simple {
                if let Simple::PseudoClass {
                    span,
                    name,
                    arguments,
                    ..
                } = simple
                    && name.text(self.source) == "global"
                {
                    if let Some(arguments) = arguments {
                        self.edits
                            .replace(Span::new(span.start_offset, arguments.start_offset), "");
                        self.edits
                            .replace(Span::new(arguments.end_offset, span.end_offset), "");
                    } else if index > 0 {
                        self.edits.replace(
                            Span::new(selector.parts[index - 1].span.end_offset, span.end_offset),
                            "",
                        );
                    } else {
                        let nested = relative.parent_rule.is_some();
                        // Svelte removes `:global` and writes the `&` before it, two edits its
                        // source map tells apart.
                        if nested && self.locations.is_some() {
                            self.edits.insert(span.start_offset, "&");
                            self.edits.replace(*span, "");
                        } else {
                            self.edits.replace(*span, if nested { "&" } else { "" });
                        }
                    }
                }
            }
            for simple in &relative.simple {
                if let Simple::PseudoClass { selectors, .. } = simple {
                    let removes = prune
                        && self.mode == RenderMode::Minify
                        && self.has_scoped_arguments(relative, simple);
                    for selector in selectors {
                        if !removes || self.used(selector) {
                            self.strip_globals(selector, prune);
                        }
                    }
                }
            }
        }
    }

    fn selector(&mut self, selector: &ComplexSelector, mut bumped: bool, prune: bool) {
        for relative in &selector.parts {
            let outer_global = relative.global || is_explicitly_global(self.source, relative);
            let standalone_function = relative.simple.len() == 1
                && relative.simple[0].is_pseudo(self.source, &["is", "where"]);
            let nesting = relative
                .simple
                .iter()
                .any(|s| matches!(s, Simple::Nesting(_)));
            if self.scoped[relative.id as usize]
                && !standalone_function
                && !nesting
                && !outer_global
            {
                let modifier = if bumped { self.repeated } else { self.modifier };
                // Svelte bumps the specificity once per scoped compound, even one it writes nothing
                // into, such as `:root:has(...)`.
                bumped = true;
                for (i, simple) in relative.simple.iter().enumerate().rev() {
                    match simple {
                        Simple::PseudoClass { span, name, .. }
                        | Simple::PseudoElement { span, name, .. } => {
                            if i == 0 && !matches!(name.text(self.source), "root" | "host") {
                                self.edits.insert(span.start_offset, modifier);
                            }
                        }
                        Simple::Universal(span) => {
                            self.edits.replace(*span, modifier);
                            break;
                        }
                        _ => {
                            self.edits.insert(simple.span().end_offset, modifier);
                            break;
                        }
                    }
                }
            }
        }
        for relative in &selector.parts {
            for simple in &relative.simple {
                if let Simple::PseudoClass { selectors, .. } = simple
                    && self.has_scoped_arguments(relative, simple)
                {
                    self.arguments(selectors, bumped, prune);
                }
            }
        }
    }

    fn has_scoped_arguments(&self, relative: &RelativeSelector, simple: &Simple) -> bool {
        !relative.global && simple.is_pseudo(self.source, &["is", "where", "has", "not"])
    }

    /// The selectors of a list. Svelte also writes the scopes an unused one holds, inside the
    /// comment around it, but marks nothing more in it as unused.
    fn arguments(&mut self, selectors: &[ComplexSelector], bumped: bool, prune: bool) {
        if prune {
            self.prune(selectors);
        }
        for selector in selectors {
            let used = !prune || self.used(selector);
            if used || self.mode != RenderMode::Minify {
                self.selector(selector, bumped, prune && used);
            }
        }
    }

    fn prune(&mut self, selectors: &[ComplexSelector]) {
        let mut i = 0;
        while i < selectors.len() {
            if self.used(&selectors[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < selectors.len() && !self.used(&selectors[i]) {
                i += 1;
            }
            let end = if i == selectors.len() {
                selectors[i - 1].span.end_offset
            } else {
                let comma = selectors[i - 1].comma.expect("a comma separates selectors");
                if start == 0 {
                    comma.end_offset
                } else {
                    comma.start_offset
                }
            };
            if self.mode == RenderMode::Minify {
                let start = if start > 0 {
                    selectors[start - 1].span.end_offset
                } else {
                    selectors[start].span.start_offset
                };
                self.edits.replace(Span::new(start, end), "");
                continue;
            }
            if start > 0 {
                self.edits.replace(
                    Span::new(
                        selectors[start - 1].span.end_offset,
                        selectors[start].span.start_offset,
                    ),
                    " /* (unused) ",
                );
                self.comment(Span::new(selectors[start].span.start_offset, end), "");
            } else {
                self.comment(
                    Span::new(selectors[start].span.start_offset, end),
                    "/* (unused) ",
                );
            }
        }
    }
}
