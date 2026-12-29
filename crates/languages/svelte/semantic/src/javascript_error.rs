//! The JavaScript errors acorn throws while upstream parses a component.

use std::cell::OnceCell;

use oxc_span::GetSpan;
use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_syntax::Parsed;
use rsvelte_svelte_syntax::parse::ParseError;
use rsvelte_svelte_syntax::syntax_tree::{Component, Style};
use rsvelte_typescript_semantic::semantic::Semantic;
use rsvelte_typescript_tree::{SyntaxError, Tree};

use crate::computation::Resolved;
use crate::resolve::Resolution;

/// The first error acorn throws while upstream parses the scripts.
///
/// That is where it stops in syntax oxc parsed, a name it declares or exports twice that oxc lets
/// TypeScript repeat, or what oxc's checker rejects after the parser, whichever comes first. Where
/// acorn stops is its own verdict, so it wins over a checker's error at the same place.
#[must_use]
pub fn first(res: &Resolution) -> Option<SyntaxError> {
    first_of(res.tree(), [res.semantic()], |_, _| true)
}

/// The [`first`] error that upstream raises as it parses, as Svelte reports it.
#[must_use]
pub fn parse_error(res: &Resolution) -> Option<Diagnostic> {
    raised_first(res.tree(), [res.semantic()], |_| true)
}

/// The [`parse_error`] upstream raises outside `c`'s script elements, given `parts`, the
/// [`Semantic::of_each_part`] of `c`'s tree.
///
/// A host that takes the scripts out before Svelte parses, as prettier-plugin-svelte does, still
/// meets it; their tags, `generics` included, it keeps as text.
#[must_use]
pub fn parse_error_outside_scripts(c: &Component, parts: &[Semantic]) -> Option<Diagnostic> {
    raised_first(&c.javascript, parts, |error| {
        let at = error.diagnostic.span.start_offset;
        !(c.scripts()).any(|script| script.span.start_offset <= at && at < script.span.end_offset)
    })
}

/// The first JavaScript syntax error upstream's parser raises in the component, of those `keep`
/// keeps.
///
/// It is in the scripts or in the template's expressions, whichever comes first, as Svelte reports
/// it. In a component the parser rejects, it is the first raised before the parser's own error.
#[must_use]
pub fn of_document(
    context: &DocumentContext<'_>,
    keep: impl Fn(&Diagnostic) -> bool,
) -> Option<Diagnostic> {
    match context.get::<Parsed>() {
        Ok(_) => {
            let res = context.get::<Resolved>().as_ref()?;
            raised_first(res.tree(), [res.semantic()], |error| {
                keep(&error.diagnostic)
            })
        }
        Err(error) => {
            let parts = Semantic::of_each_part(error.read());
            // Acorn has read the token the parser stops at.
            raised_first(error.read(), &parts, |javascript| {
                javascript.reported_at() <= error.raised_at() && keep(&javascript.diagnostic)
            })
        }
    }
}

/// [`rsvelte_svelte_syntax::fully_parsed`], whose error is the one upstream raises first.
///
/// Acorn throws in a part as the parser reads it: before the parser stops, before the style
/// sheet's error when the part comes before the sheet, and at what oxc's parser leaves to its
/// checker, which [`parse_error`] finds in a component that parsed.
///
/// # Errors
///
/// The first error upstream's parser raises.
pub fn fully_parsed<'a>(context: &'a DocumentContext<'_>) -> Result<&'a Component, Diagnostic> {
    let error = match rsvelte_svelte_syntax::fully_parsed(context) {
        Ok(component) => {
            let res = context.get::<Resolved>().as_ref();
            return res.and_then(parse_error).map_or(Ok(component), Err);
        }
        Err(error) => error,
    };
    // A parsed component's error is its style sheet's; [`of_document`] knows where the parser
    // raised a parse error.
    let raised_at = (context.get::<Parsed>().as_ref().ok())
        .and_then(|component| component.style.as_ref())
        .map_or(u32::MAX, Style::raised_at);
    let javascript = of_document(context, |javascript| {
        javascript.span.start_offset < raised_at
    });
    Err(javascript.unwrap_or_else(|| error.clone()))
}

/// The component upstream's parser reads from the source `parsed` is of, which its loose parser
/// reads when `loose`.
///
/// # Errors
///
/// The first error upstream's parser raises, as [`fully_parsed`] finds it. The loose parser goes
/// on past one in an expression or a declaration tag, which the component keeps as oxc read it.
pub fn read(parsed: Result<Component, ParseError>, loose: bool) -> Result<Component, Diagnostic> {
    let javascript = |tree: &Tree, raised: &dyn Fn(u32) -> bool| {
        let recovered = OnceCell::new();
        raised_first(tree, &Semantic::of_each_part(tree), |error| {
            let at = error.reported_at();
            raised(at) && !(loose && recovered.get_or_init(|| recovered_parts(tree)).holds(at))
        })
    };
    match parsed {
        Err(error) => {
            // Acorn has read the token the parser stops at.
            let first = javascript(error.read(), &|at| at <= error.raised_at());
            Err(first.unwrap_or_else(|| error.into()))
        }
        Ok(component) => {
            let sheet = component.style_error().cloned();
            let raised_at = (component.style.as_ref())
                .filter(|_| sheet.is_some())
                .map_or(u32::MAX, Style::raised_at);
            let first = javascript(&component.javascript, &|at| at < raised_at);
            first.or(sheet).map_or(Ok(component), Err)
        }
    }
}

/// What the loose parser goes on after: the template's expressions, `{let}` and `{const}` tags,
/// and the value of a `{@const}`.
fn recovered_parts(tree: &Tree) -> Parts {
    let expressions = tree.expressions().map(|(_, expression)| expression.span());
    let declarations = tree.declarations().filter_map(|(identifier, declaration)| {
        if !tree.is_assembled(identifier) {
            return Some(declaration.span);
        }
        Some(declaration.declarations.first()?.init.as_ref()?.span())
    });
    Parts::new(expressions.chain(declarations))
}

/// The parts whose names acorn declares as it parses: a snippet's parameters and a `{let}` or
/// `{const}` tag. Upstream reads the pattern of a `{@const}` as one it assigns to.
fn declaring_parts(tree: &Tree) -> Parts {
    let parameters = tree.parameters().map(|(_, parameters)| parameters.span);
    let declarations = (tree.declarations())
        .filter(|&(identifier, _)| !tree.is_assembled(identifier))
        .map(|(_, declaration)| declaration.span);
    Parts::new(parameters.chain(declarations))
}

/// Parts of a component, none inside another.
struct Parts(Vec<oxc_span::Span>);

impl Parts {
    fn new(parts: impl Iterator<Item = oxc_span::Span>) -> Self {
        let mut parts: Vec<_> = parts.collect();
        parts.sort_unstable_by_key(|part| part.start);
        Self(parts)
    }

    fn holds(&self, at: u32) -> bool {
        self.around(at).is_some()
    }

    fn around(&self, at: u32) -> Option<oxc_span::Span> {
        let after = self.0.partition_point(|part| part.start <= at);
        self.0[..after].last().copied().filter(|part| at < part.end)
    }
}

/// The [`first_of`] error that upstream raises as it parses, as Svelte reports it. A name the
/// template declares twice in two parts is not one: upstream's `declaration_duplicate`, raised
/// later.
fn raised_first<'s>(
    tree: &Tree,
    semantics: impl IntoIterator<Item = &'s Semantic>,
    keep: impl Fn(&SyntaxError) -> bool,
) -> Option<Diagnostic> {
    // Of the one analysis that covers the template.
    let redeclared = OnceCell::new();
    let declaring = OnceCell::new();
    first_of(tree, semantics, |error, redeclared_by| {
        let template = redeclared_by.is_some_and(|semantic| {
            outside_programs(tree, &error.diagnostic)
                && (error.redeclared_at).is_some_and(|at| {
                    let before =
                        (redeclared.get_or_init(|| semantic.redeclared_in_host_scopes())).get(&at);
                    before.is_some_and(|&before| {
                        let part = (declaring.get_or_init(|| declaring_parts(tree))).around(at);
                        part.is_none_or(|part| before < part.start)
                    })
                })
        });
        !template && keep(error)
    })
    .map(rsvelte_svelte_syntax::parse::javascript_failure)
}

/// The first error acorn throws in `tree`'s parts, which `semantics` analyze, of those `keep`
/// keeps, given the analysis of a name declared again: oxc's TS2300 or acorn's own.
fn first_of<'s>(
    tree: &Tree,
    semantics: impl IntoIterator<Item = &'s Semantic>,
    keep: impl Fn(&SyntaxError, Option<&Semantic>) -> bool,
) -> Option<SyntaxError> {
    let analyzed = semantics.into_iter().flat_map(|semantic| {
        // Every error: one upstream raises later than parsing can hide the next.
        let checked = (semantic.javascript_syntax_errors().iter()).map(move |error| {
            let redeclared = error.typescript_code == Some(2300);
            (error.clone(), redeclared.then_some(semantic))
        });
        let redeclared = (semantic.acorn_redeclaration()).map(|error| (error, Some(semantic)));
        let exported_again = (semantic.acorn_duplicate_export()).map(|error| (error, None));
        checked.chain(redeclared).chain(exported_again)
    });
    // The first rejection outside the programs is kept apart, as one in a program can hide it.
    (tree.acorn_rejection().into_iter())
        .chain(tree.acorn_rejection_outside_programs())
        .map(|error| (error, None))
        .chain(analyzed)
        .filter(|(error, _)| !tree.unread_by_acorn(error.reported_at()))
        .filter(|(error, redeclared_by)| keep(error, *redeclared_by))
        .min_by_key(|(error, _)| error.reported_at())
        .map(|(error, _)| error)
}

/// Whether `error` is outside the programs of `tree`, the component's scripts.
fn outside_programs(tree: &Tree, error: &Diagnostic) -> bool {
    let start = error.span.start_offset;
    !tree
        .programs()
        .any(|(_, program)| program.span.start <= start && start < program.span.end)
}

#[cfg(test)]
mod tests;
