//! The scripts the plugin prints as they are, because its parser for them throws.

use oxc_ast::ast::{
    AccessorProperty, ArrowFunctionExpression, BindingIdentifier, Class, ClassElement, Expression,
    Function, IdentifierReference, PrivateIdentifier, Program, PropertyDefinition, StaticBlock,
    Super, WithClause, WithClauseKeyword,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, SourceType};
use oxc_syntax::scope::ScopeFlags;
use rsvelte_svelte_syntax::syntax_tree::{Component, Script, TokenType};
use rsvelte_typescript_tree::{Reader, Recorded, SyntaxError, holds_non_ecmascript_whitespace};

use super::javascript::{reads_as_jsx, script_errors};
use super::{R, ScriptParser, Span, Unsupported, in_typescript, javascript_scripts, script_parser};

/// How the plugin's parsers read the top-level scripts' bodies.
pub(super) struct Readings {
    /// The bodies it keeps as they are, as its parser throws on them.
    pub(super) kept: Vec<Span>,
    /// The bodies that parse only with JSX, which the component's program does not read.
    pub(super) jsx: Vec<Span>,
}

/// The [`Readings`] of the scripts; `rejected` are the errors a module rejects, in source order.
pub(super) fn readings(c: &Component, source_text: &str, rejected: &[SyntaxError]) -> R<Readings> {
    // The tree holds what oxc read before an error it stopped at, so a script with errors is read
    // again.
    let whitespace = |body: Span| {
        let in_tree = (c.javascript.non_ecmascript_whitespace().iter())
            .any(|&at| body.start_offset <= at && at < body.end_offset);
        in_tree
            || script_errors(c, body).next().is_some()
                && holds_non_ecmascript_whitespace(body.text(source_text), SourceType::tsx())
    };
    let mut unparsed_scripts: Vec<Span> = (c.scripts())
        .filter(|script| {
            script_parser(&script.attributes, source_text).throws_on_non_ecmascript_whitespace()
                && whitespace(script.content)
        })
        .map(|script| script.content)
        .collect();
    let jsx: Vec<Span> = javascript_scripts(c, source_text)
        .map(|script| script.content)
        .filter(|&body| {
            !unparsed_scripts.contains(&body)
                && script_errors(c, body).next().is_some()
                && reads_as_jsx(body.text(source_text))
        })
        .collect();
    let read = [unparsed_scripts.as_slice(), &jsx].concat();
    unparsed_scripts.extend(thrown_scripts(c, source_text, &read)?);
    let unparsed = |scripts: &[Span], span: Span| {
        scripts.iter().any(|body| {
            body.start_offset <= span.start_offset && span.end_offset <= body.end_offset
        })
    };
    // The parser reads each script whole, so an error it reads on leaves the next one to decide.
    // The plugin keeps a script's tag, `generics` included, as text.
    let in_tag = |rejected: &SyntaxError| {
        let at = rejected.diagnostic.span.start_offset;
        (c.scripts())
            .any(|script| script.span.start_offset <= at && at < script.content.start_offset)
    };
    // Nor does it read a JSON script as code.
    let in_json = |rejected: &SyntaxError| {
        let at = rejected.diagnostic.span.start_offset;
        (c.scripts()).any(|script| {
            script_parser(&script.attributes, source_text) == ScriptParser::Json
                && script.span.start_offset <= at
                && at <= script.span.end_offset
        })
    };
    for rejected in rejected.iter().filter(|rejected| {
        !in_tag(rejected) && !in_json(rejected) && !read_in_template(c, rejected)
    }) {
        if !unparsed(&unparsed_scripts, rejected.diagnostic.span)
            && !unparsed(&jsx, rejected.diagnostic.span)
        {
            unparsed_scripts.extend(unparsed_script(c, source_text, rejected)?);
        }
    }
    let shaped = [
        overriding_script(c, source_text),
        assertion_script(c, source_text),
    ]
    .into_iter()
    .flatten()
    .chain(arguments_in_class_scripts(c, source_text));
    for body in shaped {
        if !unparsed(&unparsed_scripts, body) && !jsx.contains(&body) {
            unparsed_scripts.push(body);
        }
    }
    Ok(Readings {
        kept: unparsed_scripts,
        jsx,
    })
}

/// The bodies of the scripts whose TypeScript errors the plugin's parser for them throws on,
/// leaving out those `read` already decides.
fn thrown_scripts(c: &Component, source_text: &str, read: &[Span]) -> R<Vec<Span>> {
    let mut thrown = Vec::new();
    for script in javascript_scripts(c, source_text) {
        let body = script.content;
        if read.contains(&body) {
            continue;
        }
        let reader = reader(script, source_text);
        let errors: Vec<&SyntaxError> = script_errors(c, body).collect();
        let Some(first) = errors.first() else {
            continue;
        };
        // oxc recovered no program from an error that stopped it, and neither parser reads on.
        let recovered = !c.javascript.get_program(script.program).span.is_empty();
        let tokens: Vec<Recorded> = (c.tokens.iter())
            .filter(|token| {
                body.start_offset <= token.span.start_offset
                    && token.span.end_offset <= body.end_offset
            })
            .filter_map(|token| match token.kind {
                TokenType::JavaScript(kind) => Some(Recorded {
                    kind: Some(kind),
                    span: token.span,
                }),
                _ => None,
            })
            .collect();
        let rejects = !recovered
            || reader
                .throws(&c.javascript, script.program, &errors, &tokens)
                .ok_or_else(|| {
                    Unsupported::at(
                        "a TypeScript error the plugin's parser may throw on",
                        first.diagnostic.span,
                    )
                })?;
        if rejects {
            thrown.push(body);
        }
    }
    Ok(thrown)
}

/// The parser the plugin reads `script` with: Prettier's `typescript` or `babel-ts`.
fn reader(script: &Script, source_text: &str) -> Reader {
    if in_typescript(script, source_text) {
        Reader::TypescriptEstree
    } else {
        Reader::BabelTypescript
    }
}

/// tsc's code for a name declared twice.
const DUPLICATE_IDENTIFIER: u32 = 2300;

/// Whether `rejected` declares a name again in the template where Svelte's parser reads it. That
/// parser reads each part of the template apart, and checks the names of a function and of a
/// snippet's parameters, but not those of a pattern.
fn read_in_template(c: &Component, rejected: &SyntaxError) -> bool {
    struct Find {
        names: oxc_span::Span,
        found: bool,
    }
    impl Find {
        const fn holds(&self, span: oxc_span::Span) -> bool {
            span.start <= self.names.start && self.names.end <= span.end
        }
    }
    impl<'a> Visit<'a> for Find {
        fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
            self.found |= self.holds(it.span);
            walk::walk_function(self, it, flags);
        }

        fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
            self.found |= self.holds(it.span);
            walk::walk_arrow_function_expression(self, it);
        }
    }
    let Some(second) = rejected.redeclared_at else {
        return false;
    };
    let first = rejected.diagnostic.span.start_offset;
    let in_script = c
        .scripts()
        .any(|script| script.content.start_offset <= second && second <= script.content.end_offset);
    if in_script {
        return false;
    }
    let mut find = Find {
        names: oxc_span::Span::new(first.min(second), first.max(second)),
        found: false,
    };
    let tree = &c.javascript;
    if tree
        .parameters()
        .any(|(_, parameters)| find.holds(parameters.span))
    {
        return false;
    }
    for (_, expression) in tree.expressions() {
        if find.holds(expression.span()) {
            find.visit_expression(expression);
        }
    }
    for (_, declaration) in tree.declarations() {
        if find.holds(declaration.span) {
            find.visit_variable_declaration(declaration);
        }
    }
    for (_, pattern) in tree.patterns() {
        if find.holds(pattern.span) {
            find.visit_formal_parameter(pattern);
        }
    }
    !find.found
}

/// The body of the JavaScript script whose tree holds an `assert { … }` import attribute clause,
/// which `babel-ts` throws on, so the plugin keeps that body as it is.
fn assertion_script(c: &Component, source_text: &str) -> Option<Span> {
    struct Find(bool);
    impl<'a> Visit<'a> for Find {
        fn visit_with_clause(&mut self, it: &WithClause<'a>) {
            self.0 |= it.keyword == WithClauseKeyword::Assert;
        }
    }
    let script = javascript_scripts(c, source_text).find(|script| {
        let mut find = Find(false);
        find.visit_program(c.javascript.get_program(script.program));
        find.0 && !in_typescript(script, source_text)
    })?;
    Some(script.content)
}

/// The bodies of the scripts `babel-ts` reads that name `arguments` in a class field's value or a
/// class static block, outside every function but an arrow one. Babel throws on each such name,
/// bound or read, where oxc reports only some.
fn arguments_in_class_scripts<'c>(
    c: &'c Component,
    source_text: &'c str,
) -> impl Iterator<Item = Span> + 'c {
    /// Each enclosing scope that decides: `true` for a field's value or a static block, `false`
    /// for a function.
    struct Find {
        scopes: Vec<bool>,
        found: bool,
    }
    impl Find {
        fn name(&mut self, name: &str) {
            self.found |= name == "arguments" && self.scopes.last() == Some(&true);
        }

        fn initializer(&mut self, value: Option<&Expression<'_>>) {
            if let Some(value) = value {
                self.scopes.push(true);
                self.visit_expression(value);
                self.scopes.pop();
            }
        }
    }
    impl<'a> Visit<'a> for Find {
        fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
            // Babel reads a declaration's name before it enters the function.
            if it.is_declaration()
                && let Some(id) = &it.id
            {
                self.visit_binding_identifier(id);
            }
            self.scopes.push(false);
            walk::walk_function(self, it, flags);
            self.scopes.pop();
        }

        fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
            self.visit_property_key(&it.key);
            self.initializer(it.value.as_ref());
        }

        fn visit_accessor_property(&mut self, it: &AccessorProperty<'a>) {
            self.visit_property_key(&it.key);
            self.initializer(it.value.as_ref());
        }

        fn visit_static_block(&mut self, it: &StaticBlock<'a>) {
            self.scopes.push(true);
            walk::walk_static_block(self, it);
            self.scopes.pop();
        }

        fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
            self.name(&it.name);
        }

        fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'a>) {
            self.name(&it.name);
        }
    }
    javascript_scripts(c, source_text)
        .filter(move |script| {
            !in_typescript(script, source_text) && {
                let mut find = Find {
                    scopes: Vec::new(),
                    found: false,
                };
                find.visit_program(c.javascript.get_program(script.program));
                find.found
            }
        })
        .map(|script| script.content)
}

/// The body of the script holding `rejected` when the plugin's parser for it throws on that error,
/// so the plugin keeps the body as it is. Otherwise the parser reads on, and as the error is the
/// analysis's, the tree is the one oxc built.
fn unparsed_script(c: &Component, source_text: &str, rejected: &SyntaxError) -> R<Option<Span>> {
    // `super` and `super()` where tsc does not allow them; Babel allows both outside every
    // function, as Prettier lets it.
    const SUPER: [u32; 2] = [2337, 2660];
    let span = rejected.diagnostic.span;
    let unknown = || Unsupported::at("code a module rejects", span);
    let script = javascript_scripts(c, source_text)
        .find(|script| {
            script.content.start_offset <= span.start_offset
                && span.end_offset <= script.content.end_offset
        })
        .ok_or_else(unknown)?;
    let program = c.javascript.get_program(script.program);
    let reader = reader(script, source_text);
    if let Some(throws) = reader.throws_without_code(program, rejected) {
        return Ok(throws.then_some(script.content));
    }
    let code = rejected.typescript_code.ok_or_else(unknown)?;
    let throws = if reader == Reader::TypescriptEstree {
        rsvelte_typescript_tree::typescript_estree_throws(code)
    } else if code == DUPLICATE_IDENTIFIER {
        // Babel throws only on a private name declared twice.
        private_name_at(program, span.start_offset)
    } else if SUPER.contains(&code) {
        super_in_function(program, span.start_offset)
    } else {
        rsvelte_typescript_tree::babel_typescript_throws(code).ok_or_else(unknown)?
    };
    Ok(throws.then_some(script.content))
}

/// The body of a script `babel-ts` reads that has an `override` member in a class that extends
/// none: Babel throws on it, so the plugin keeps that body as it is. Only TypeScript has the
/// modifier.
fn overriding_script(c: &Component, source_text: &str) -> Option<Span> {
    struct Find(bool);
    impl<'a> Visit<'a> for Find {
        fn visit_class(&mut self, it: &Class<'a>) {
            self.0 |= it.heritage.is_none()
                && it.body.body.iter().any(|element| match element {
                    ClassElement::MethodDefinition(member) => member.r#override,
                    ClassElement::PropertyDefinition(member) => member.r#override,
                    ClassElement::AccessorProperty(member) => member.r#override,
                    ClassElement::StaticBlock(_) | ClassElement::TSIndexSignature(_) => false,
                });
            walk::walk_class(self, it);
        }
    }
    let script = javascript_scripts(c, source_text).find(|script| {
        script.typescript && !in_typescript(script, source_text) && {
            let mut find = Find(false);
            find.visit_program(c.javascript.get_program(script.program));
            find.0
        }
    })?;
    Some(script.content)
}

/// Whether a `super` that starts at `offset` in `program` is inside a function or a class
/// member's initializer, where Babel's scope no longer allows it.
fn super_in_function(program: &Program<'_>, offset: u32) -> bool {
    struct Find {
        offset: u32,
        depth: u32,
        found: bool,
    }
    impl<'a> Visit<'a> for Find {
        fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
            self.depth += 1;
            walk::walk_function(self, it, flags);
            self.depth -= 1;
        }

        fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
            self.visit_property_key(&it.key);
            self.depth += 1;
            if let Some(value) = &it.value {
                self.visit_expression(value);
            }
            self.depth -= 1;
        }

        fn visit_accessor_property(&mut self, it: &AccessorProperty<'a>) {
            self.visit_property_key(&it.key);
            self.depth += 1;
            if let Some(value) = &it.value {
                self.visit_expression(value);
            }
            self.depth -= 1;
        }

        fn visit_static_block(&mut self, it: &StaticBlock<'a>) {
            self.depth += 1;
            walk::walk_static_block(self, it);
            self.depth -= 1;
        }

        fn visit_super(&mut self, it: &Super) {
            self.found |= it.span.start == self.offset && self.depth > 0;
        }
    }
    let mut find = Find {
        offset,
        depth: 0,
        found: false,
    };
    find.visit_program(program);
    find.found
}

/// Whether a private name starts at `offset` in `program`.
fn private_name_at(program: &Program<'_>, offset: u32) -> bool {
    struct Find(u32, bool);
    impl<'a> Visit<'a> for Find {
        fn visit_private_identifier(&mut self, it: &PrivateIdentifier<'a>) {
            self.1 |= it.span.start == self.0;
        }
    }
    let mut find = Find(offset, false);
    find.visit_program(program);
    find.1
}
