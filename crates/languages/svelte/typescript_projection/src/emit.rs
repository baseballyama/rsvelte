use std::fmt::Write as _;

use rsvelte_kernel::output::emitter::{Atom, Emitter};
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::Range;

use crate::syntax_tree::{Node, NodeIdentifier, SourceExpression, Spelling, SyntaxTree};

/// An emitter sized from the source, so that half the projections never grow.
fn projection_emitter(source: usize) -> Emitter {
    // Corpus medians: 3.3 bytes per source byte, a mapping per 16 bytes, an atom per 50.
    Emitter::with_capacity(source * 33 / 10, source / 16, source / 50)
}

/// The projection of the component at `path`, whose name its default export declares; svelte2tsx
/// names a component without a file, an empty `path`, `$$Component`.
#[must_use]
pub fn emit(tree: &SyntaxTree, source: &str, path: &str) -> Emitter {
    print(tree, source, path, None)
}

/// [`emit`], with the declaration of the default export at the start of the component, where an
/// editor goes from a name that imports it, and a point at the end of each copy.
pub(crate) fn emit_for_editor(tree: &SyntaxTree, source: &str, path: &str) -> Emitter {
    let mut output = print(tree, source, path, Some(Span::new(0, 0)));
    mark_ends(&mut output);
    output
}

/// Adds a point at the end of each copy that no other segment starts at.
///
/// The checker reads a copy as ending before its end, and offers a name to import only where the
/// cursor maps back to the component, so none at the end of the word being typed.
fn mark_ends(output: &mut Emitter) {
    let copies = || output.mappings.iter().filter(|copy| copy.len > 0);
    let mut starts: Vec<u32> = (copies().map(|copy| copy.generated))
        .chain(output.atoms.iter().map(|atom| atom.generated.start_offset))
        .collect();
    starts.sort_unstable();
    let ends: Vec<Atom> = copies()
        .map(|copy| (copy.generated + copy.len, copy.source_text + copy.len))
        .filter(|(generated, _)| starts.binary_search(generated).is_err())
        .map(|(generated, original)| Atom {
            generated: Span::new(generated, generated),
            original: Span::new(original, original),
        })
        .collect();
    output.atoms.extend(ends);
    output.atoms.sort_by_key(|atom| atom.generated.start_offset);
}

fn print(tree: &SyntaxTree, source: &str, path: &str, declared: Option<Span>) -> Emitter {
    let mut printer = Printer {
        tree,
        source,
        default_export: if path.is_empty() {
            "$$Component".to_owned()
        } else {
            default_export_name(path)
        },
        declared,
        output: projection_emitter(source.len()),
        indent: 0,
        in_type: false,
    };
    printer.output.push(";\n");
    printer.children(tree.root());
    // The database keeps the projection, so spare room would stay live: 3.6% more peak memory.
    printer.output.out.shrink_to_fit();
    printer.output
}

/// svelte2tsx's `classNameFromFilename`: the name a component's default export declares.
///
/// It is the part of the file name before the first `.` in `PascalCase`, without the characters
/// a name cannot have, and with the suffix that keeps it apart from the component's own names.
#[must_use]
fn default_export_name(path: &str) -> String {
    const SUFFIX: &str = "__SvelteComponent_";
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = file.split('.').next().unwrap_or(file);
    // One allocation per document: the name never outgrows the stem, an `A` and the suffix.
    let mut out = String::with_capacity(1 + stem.len() + SUFFIX.len());
    let valid = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    // A name starts at its first letter; JavaScript's `substr(-1)` keeps the last character
    // when there is none.
    let start = stem
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or_else(|| {
            out.push('A');
            stem.char_indices()
                .rfind(|(_, c)| valid(c))
                .map_or(stem.len(), |(i, _)| i)
        });
    let mut upper = true;
    for c in stem[start..].chars().filter(valid) {
        if matches!(c, '_' | '-') {
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out.push_str(SUFFIX);
    out
}

struct Printer<'a> {
    tree: &'a SyntaxTree,
    source: &'a str,
    /// The default export's name, which the projection writes several times.
    default_export: String,
    /// Where the declaration of the default export maps to, until it is written.
    declared: Option<Span>,
    output: Emitter,
    indent: usize,
    /// Inside a `JSDoc` type, where a JavaScript projection prints types as TypeScript does.
    in_type: bool,
}

mod component;
mod contract;
mod generic;
mod javascript;
mod string;

impl Printer<'_> {
    fn children(&mut self, range: Range) {
        for &identifier in self.tree.children(range) {
            self.indentation();
            self.node(identifier);
        }
    }

    fn property(
        &mut self,
        name: Span,
        spelling: Spelling,
        value: NodeIdentifier,
        end: Option<u32>,
    ) {
        // svelte2tsx quotes every name, and a finding on it covers the name without quotes.
        let start = self.output.out.len() as u32;
        self.output.push("\"");
        match spelling {
            Spelling::AsWritten => self.output.push(name.text(self.source)),
            Spelling::Typed => self.output.copy(self.source, name),
            Spelling::Lowercase => {
                for c in name.text(self.source).chars().flat_map(char::to_lowercase) {
                    self.output.push_char(c);
                }
            }
            Spelling::Event => {
                self.output.push("on:");
                self.output.push(name.text(self.source));
            }
        }
        self.output.push("\"");
        if spelling != Spelling::Typed {
            // An `end` inside the name shortens what a finding on it covers.
            let original = match end {
                Some(end) if end < name.end_offset => Span::new(name.start_offset, end),
                _ => name,
            };
            self.output.atom_since(start, original);
        }
        if let Some(end) = end {
            self.output.mark(end);
        }
        self.output.push(": ");
        self.node(value);
        self.output.push(",\n");
    }

    /// `target = value`, or `target = value as T` for svelte2tsx's one-way binding.
    fn assignment(&mut self, target: NodeIdentifier, value: NodeIdentifier) {
        let assertion = if let Node::Asserted { target, assertion } = self.tree.node(target) {
            self.node(target);
            Some(assertion)
        } else {
            self.node(target);
            None
        };
        self.output.push(" = ");
        self.node(value);
        if let Some(assertion) = assertion {
            self.output.copy(self.source, assertion);
        }
    }

    /// `value`, as a range whose findings svelte-check hides.
    fn ignored_range(&mut self, value: NodeIdentifier) {
        let start = self.output.out.len() as u32;
        self.node(value);
        self.output.ignore_since(start);
    }

    fn node(&mut self, identifier: NodeIdentifier) {
        match self.tree.node(identifier) {
            Node::Program { span, end_tag } => {
                self.output.copy(self.source, span);
                self.program_end(end_tag);
            }
            Node::Source(expression) => self.source_expression(expression),
            Node::Expression(value) => {
                self.output.push("(");
                self.source_expression(value);
                self.output.push(");\n");
            }
            Node::Statement(expression) => {
                self.node(expression);
                self.output.push(";\n");
            }
            Node::Identifier(name) => self.output.push(name),
            Node::IdentifierAt { name, at } => self.output.atom(name, Span::new(at, at)),
            Node::Instance { tag, depth, at } => self.instance(tag, depth, at),
            Node::AnyComponent => self.output.push("__rsvelte_any_component"),
            Node::StringLiteralAt { value, at } => self.string_literal_at(value, at),
            Node::StringLiteral(value) => self.node_string_literal(value),
            Node::ComputedStringLiteral { first, len } => self.computed_string_literal(first, len),
            Node::TextChunk(_) => unreachable!("a text chunk is read only by its string literal"),
            Node::Member { object, property } => {
                self.node(object);
                self.output.push(".");
                self.node(property);
            }
            node @ (Node::Call { .. } | Node::New { .. }) => self.call(node),
            Node::Let { name, value } => self.declaration("let ", name, value),
            Node::ForOf {
                binding,
                iterable,
                body,
            } => self.for_of(binding, iterable, body),
            Node::Assignment { target, value } => self.assignment(target, value),
            Node::Object { properties } => self.object(properties, None),
            Node::Block { body } => {
                self.output.push("{\n");
                self.body(body);
                self.output.push("}\n");
            }
            Node::If {
                test,
                consequent,
                alternate,
            } => self.branch(test, consequent, alternate),
            Node::Property {
                name,
                spelling,
                value,
                end,
            } => self.property(name, spelling, value, end),
            node @ (Node::SnippetProperty { .. }
            | Node::SnippetNames { .. }
            | Node::ImplicitChildren(_)) => self.component_part(node),
            Node::Shorthand(value) => {
                self.node(value);
                self.output.push(",\n");
            }
            Node::Spread { value, dots } => {
                self.output.atom_at("...", dots);
                self.output.push("(");
                self.node(value);
                self.output.push("),\n");
            }
            Node::ComputedProperty { key, value } => {
                self.output.push("[");
                self.node(key);
                self.output.push("]: ");
                self.node(value);
                self.output.push(",\n");
            }
            Node::UnmappedSource(span) => self.output.push(span.text(self.source)),
            Node::Gap(span) => {
                self.output.copy(self.source, span);
                self.output.push("\n");
            }
            Node::Commented { comments, value } => self.commented(comments, value),
            Node::IgnoredRange(value) => self.ignored_range(value),
            Node::Ignored(statement) => self.ignored(statement),
            Node::Moved(span) => self.moved(span),
            Node::Parenthesized(value) => {
                self.output.push("(");
                self.node(value);
                self.output.push(")");
            }
            node @ (Node::Snippet { .. }
            | Node::Arrow { .. }
            | Node::Statements(_)
            | Node::Await(_)
            | Node::Index { .. }
            | Node::Try { .. }
            | Node::Template { .. }) => self.template_part(node),
            Node::Boolean => self.output.push("true"),
            Node::String { parts, template } => self.string(parts, template),
            Node::Text(_) => unreachable!("text is printed only inside a string literal"),
            Node::TypeParameter { .. } => unreachable!("type parameters are printed as a list"),
            node => self.contract_node(node),
        }
    }

    fn ignored(&mut self, statement: NodeIdentifier) {
        self.output.push("// @ts-ignore\n");
        self.indentation();
        self.node(statement);
        self.output.push(";\n");
    }

    /// The statement at `span` and a point at its end, where TypeScript inserts after it.
    fn moved(&mut self, span: Span) {
        self.output.copy(self.source, span);
        self.output.mark(span.end_offset);
        let end = Span::new(span.end_offset, span.end_offset);
        self.output.atom("", end);
        self.output.push(";\n");
    }

    /// `value` after `comments`, each on lines of their own.
    fn commented(&mut self, comments: Span, value: NodeIdentifier) {
        self.output.push("\n");
        self.output.atom(comments.text(self.source), comments);
        self.output.push("\n");
        self.node(value);
    }

    pub(super) fn push_default_export(&mut self) {
        // Each form writes the declaration before the other uses.
        self.output
            .atom_at(&self.default_export, self.declared.take());
    }

    fn program_end(&mut self, end_tag: Option<Span>) {
        self.output.push("\n");
        self.output.atom_at(";", end_tag);
        self.output.push("\n\n");
    }

    fn separated(&mut self, parts: Range, separator: &str) {
        for (index, &part) in self.tree.children(parts).iter().enumerate() {
            if index != 0 {
                self.output.push(separator);
            }
            self.node(part);
        }
    }

    fn indentation(&mut self) {
        for _ in 0..self.indent {
            self.output.push("  ");
        }
    }

    /// A function or a block of the template. A snippet's inner `async` function lets its body
    /// hold `{#await}`.
    fn template_part(&mut self, node: Node) {
        let Node::Snippet {
            name,
            type_parameters,
            parameters,
            body,
        } = node
        else {
            match node {
                Node::Statements(statements) => {
                    self.output.push("\n");
                    self.children(statements);
                }
                Node::Index { object, index } => {
                    self.node(object);
                    self.output.push("[");
                    self.node(index);
                    self.output.push("]");
                }
                Node::Await(value) => {
                    self.output.push("await (");
                    self.node(value);
                    self.output.push(")");
                }
                Node::Try { body, catch } => {
                    self.output.push("try {\n");
                    self.body(body);
                    self.output.push("} catch (__rsvelte_error) {\n");
                    self.body(catch);
                    self.output.push("}\n");
                }
                Node::Arrow { body } => {
                    self.output.push("() => {\n");
                    self.body(body);
                    self.output.push("}");
                }
                Node::Template { body, head } => {
                    self.output.atom_at("async () => {", head);
                    self.output.push("\n");
                    self.body(body);
                    self.output.push("}");
                }
                _ => unreachable!("a template declaration"),
            }
            return;
        };
        self.output.push("const ");
        self.node(name);
        self.output.push(" = ");
        if let Some(type_parameters) = type_parameters {
            self.node(type_parameters);
        }
        match parameters {
            Some(parameters) => self.node(parameters),
            None => self.output.push("()"),
        }
        if !self.tree.javascript {
            self.output.push(": ReturnType<import('svelte').Snippet>");
        }
        self.output.push(" => {\n");
        self.indent += 1;
        self.indentation();
        self.output.push("async () => {\n");
        self.body(body);
        self.output.push("};\n");
        self.indentation();
        self.output.push("return __rsvelte_snippet_return;\n");
        self.indent -= 1;
        self.indentation();
        self.output.push("};\n");
    }

    fn body(&mut self, body: Range) {
        self.indent += 1;
        self.children(body);
        self.indent -= 1;
        self.indentation();
    }

    /// The object of `properties`, whose braces map to `at`'s spans, so that a finding on all of
    /// it does.
    fn object(&mut self, properties: Range, at: Option<(Span, Option<Span>)>) {
        let (open, close) = at.map_or((None, None), |(open, close)| (Some(open), close));
        if self.tree.children(properties).is_empty() {
            self.output.atom_at("{", open);
            self.output.atom_at("}", close.or(open));
        } else {
            self.output.atom_at("{", open);
            self.output.push("\n");
            self.body(properties);
            self.output.atom_at("}", close);
        }
    }

    fn call(&mut self, node: Node) {
        let arguments = match node {
            Node::Call { callee, arguments } => {
                self.node(callee);
                arguments
            }
            Node::New {
                callee,
                arguments,
                at,
            } => {
                self.output.push("new ");
                self.output.atom("(", Span::new(at, at));
                self.node(callee);
                self.output.push(")");
                arguments
            }
            _ => unreachable!("only a call or a construction is emitted as one"),
        };
        self.output.push("(");
        for (index, &argument) in self.tree.children(arguments).iter().enumerate() {
            if index != 0 {
                self.output.push(", ");
            }
            self.node(argument);
        }
        self.output.push(")");
    }

    fn for_of(&mut self, binding: NodeIdentifier, iterable: NodeIdentifier, body: Range) {
        self.output.push("for (let ");
        self.node(binding);
        self.output.push(" of ");
        self.node(iterable);
        self.output.push(") {\n");
        self.body(body);
        self.output.push("}\n");
    }

    fn branch(&mut self, test: NodeIdentifier, consequent: Range, alternate: Option<Range>) {
        self.output.push("if (");
        self.node(test);
        self.output.push(") {\n");
        self.body(consequent);
        self.output.push("}");
        if let Some(body) = alternate {
            self.output.push(" else {\n");
            self.body(body);
            self.output.push("}");
        }
        self.output.push("\n");
    }

    fn source_expression(&mut self, expression: SourceExpression) {
        // Only an editor's reading has an empty one, `{}`, where a person types next.
        if expression.span.is_empty() {
            self.output.atom("", expression.span);
            return;
        }
        self.output.copy(self.source, expression.span);
        self.output.mark(expression.end);
    }
}

impl Printer<'_> {
    /// svelte2tsx's `InlineComponent` name of a component's instance, mapped to `at` when there
    /// is one: `$$_`, its `sanitizePropName` of the tag reversed, so that TypeScript suggests no
    /// generated name for an undeclared component, and the depth.
    fn instance(&mut self, tag: Span, depth: u32, at: Option<u32>) {
        let start = self.output.out.len() as u32;
        let tag = tag.text(self.source);
        if tag == "svelte:self" {
            self.output.push("$$_svelteself");
        } else {
            self.output.push("$$_");
            for c in reversed_prop_name(tag) {
                self.output.push_char(c);
            }
        }
        write!(self.output.out, "{depth}").expect("writing to a String cannot fail");
        if let Some(at) = at {
            self.output.atom_since(start, Span::new(at, at));
        }
    }
}

/// svelte2tsx's `sanitizePropName` of `tag`, reversed: each UTF-16 code unit outside
/// `[0-9A-Za-z$_]` is a `_`.
fn reversed_prop_name(tag: &str) -> impl Iterator<Item = char> + '_ {
    tag.chars().rev().flat_map(|c| {
        let kept = c.is_ascii_alphanumeric() || c == '$' || c == '_';
        let (c, units) = if kept { (c, 1) } else { ('_', c.len_utf16()) };
        std::iter::repeat_n(c, units)
    })
}

#[cfg(test)]
mod tests;
