//! Where acorn fails, or reads what oxc rejects, for a host that reports as acorn does.

use oxc_ast::AstType;
use oxc_diagnostics::OxcDiagnostic;
use oxc_parser::{Kind, Token};
use oxc_span::Span;

use super::locator::arrow::{AcornStop, ArrowHead};
use super::locator::{Find, Holder, Locator, Reading, locate};
use super::word::{Home, home};
use super::{Unchecked, typescript_code};
use crate::TypeScriptReader;

mod arguments;
mod lexer;
mod modifiers;
mod number;
use arguments::{ARGUMENTS_IN_STATIC_BLOCK, in_static_block};
pub(crate) use lexer::lexer_failure;
pub(crate) use modifiers::Heads;
pub(crate) use number::shorter_number;
use number::stops_after_number;

const DECLARATION_IN_SINGLE_STATEMENT: &str =
    "Declaration cannot appear in a single-statement context";

/// Whether a host reports `error`, in the part whose tree `visit` walks and whose class members'
/// and parameters' heads are `heads`: not when its code is one of `unchecked`, the rules the
/// host's parser does not check, nor, for a host that reads as acorn, with `reader` reading its
/// TypeScript, where acorn reads the text oxc rejects.
pub(crate) fn reported(
    error: &OxcDiagnostic,
    unchecked: Unchecked,
    reader: Option<TypeScriptReader>,
    heads: &Heads<'_>,
    visit: impl FnOnce(&mut Locator),
) -> bool {
    let number = (error.code.scope.as_deref() == Some("TS"))
        .then(|| error.code.number.as_deref())
        .flatten();
    if number.is_none() && error.message == ARGUMENTS_IN_STATIC_BLOCK {
        return reader.is_none() || in_static_block(error, visit);
    }
    // acorn-typescript reads a TypeScript declaration wherever it reads a statement, and so does
    // TypeScript's parser: only its checker refuses one as the body of an `if` or a loop. Its
    // emit keeps a class there, which acorn then refuses.
    if number.is_none() && error.message == DECLARATION_IN_SINGLE_STATEMENT {
        let Some(label) = error.labels.first() else {
            return true;
        };
        let (start, end) = (label.offset(), label.offset() + label.len());
        return match reader {
            None => true,
            Some(TypeScriptReader::AcornTypescript) => false,
            Some(TypeScriptReader::Erasing) => locate(start, end, Find::KeptClass, visit).is_some(),
        };
    }
    number.is_none_or(|number| {
        let accepted =
            reader.is_some_and(|reader| acorn_accepts(error, number, reader, heads, visit));
        !(unchecked.contains(number) || accepted)
    })
}

/// Whether acorn reads the text oxc rejects with `error`, whose code is `number`, without failing.
#[cold]
fn acorn_accepts(
    error: &OxcDiagnostic,
    number: &str,
    reader: TypeScriptReader,
    heads: &Heads<'_>,
    visit: impl FnOnce(&mut Locator),
) -> bool {
    let Some(label) = error.labels.first() else {
        return false;
    };
    let (start, end) = (label.offset(), label.offset() + label.len());
    match number {
        "1047" => optional_rest(start, end, visit),
        "1200" => arrow_head(start, visit).is_some_and(|head| head.is_taken()),
        // acorn-typescript reads a comma after the last type argument.
        "1009" if reader == TypeScriptReader::AcornTypescript => {
            locate(start, end, Find::InType { parameters: false }, visit).is_some()
        }
        // TypeScript's emit keeps an abstract member's body and drops `abstract`, also on a
        // private name that oxc labels instead of the modifier, and lowers a parameter property
        // with a binding pattern as a plain parameter.
        "1187" | "1242" | "1245" | "1318" | "18019" if reader == TypeScriptReader::Erasing => true,
        // TypeScript's emit assigns a class a namespace exports as its default to the namespace.
        "1319" if reader == TypeScriptReader::Erasing => heads.default_class_at(start),
        // A reserved word that names a type, or a type parameter the emit erases.
        "1212" => {
            let parameters = reader == TypeScriptReader::Erasing;
            locate(start, end, Find::InType { parameters }, visit).is_some()
        }
        // An `await` where acorn reads it as the keyword: an enum at the top level is one.
        "1308" => home(start, end, std::iter::empty(), visit).is_some_and(Home::awaits),
        // acorn-typescript reads any statement in an ambient namespace, which upstream then
        // refuses as a namespace with values, and checks the body of a function declaration only.
        // Nor does it check a declaration's name against the type keywords, such as `class any {}`;
        // the emit erases such declarations, or keeps a class or an enum as JavaScript. It reads
        // a namespace or a module declaration in any statement position, where the emit keeps one
        // with values. It reads `global {}` without `declare` too, which the emit lowers as a
        // namespace named `global`. It reads a definite assignment assertion wherever it reads a
        // type annotation.
        "1036" | "1234" | "1235" | "1255" | "2368" | "2414" | "2427" | "2431" | "2457" | "2670" => {
            true
        }
        // The emit keeps an import alias of a name in any statement list as a `var`.
        "1232" if reader == TypeScriptReader::Erasing => {
            locate(start, end, Find::NameAlias, visit).is_some()
        }
        "1183" => locate(start, end, Find::Implementation, visit).is_none(),
        // acorn-typescript refuses `declare` on an accessor in its own words.
        "1024" | "1031"
            if reader == TypeScriptReader::AcornTypescript
                && matches!(heads.word_at(start), Some(Kind::Declare | Kind::Readonly)) =>
        {
            let accessor = heads.word_at(start) == Some(Kind::Readonly);
            locate(start, end, Find::GenericMethodModifier { accessor }, visit)
                .is_some_and(|(head, _)| heads.modifier_at(head, start))
        }
        // acorn reads a default value in the parameters of a function without a body, and
        // rejects one in a signature in its own words.
        "2371" => locate(start, end, Find::BodilessParameter, visit).is_some(),
        // Svelte reads a block's binding pattern as the target of an assignment, which may await.
        "2524" => matches!(
            locate(start, end, Find::BlockPattern, visit),
            Some((_, AstType::FormalParameter))
        ),
        // acorn-typescript reads a class accessor without a body as a signature.
        "1005" => locate(start, end, Find::BodilessAccessor, visit).is_some(),
        // acorn checks a parameter's name only where its function has a body; acorn-typescript
        // checks no type parameter's.
        "1100" => locate(start, end, Find::UncheckedName, visit).is_some(),
        // In an ambient context acorn-typescript checks a variable's initializer once it has read
        // the declaration, as the tree's walk does, and a class field's only where its name is
        // public.
        "1039" => locate(start, end, Find::PublicFieldValue, visit).is_none(),
        // acorn-typescript checks no interface, public class member, enum member, nor parameter
        // of a signature or of a function without a body, and a type alias only against the
        // types before it.
        "2300" => {
            let Some(second) = error.labels.get(1) else {
                return false;
            };
            let second = (second.offset(), second.offset() + second.len());
            let locator = redeclared((start, end), second, visit);
            // The redeclarations of what the emit rewrites, and of a name acorn does not declare,
            // are left to acorn's scope.
            let rewritten = locator.rewritten == Some(true) && reader == TypeScriptReader::Erasing;
            if rewritten || locator.bodiless {
                return true;
            }
            match locator.found {
                Some((
                    _,
                    AstType::TSInterfaceDeclaration
                    | AstType::PropertyDefinition
                    | AstType::MethodDefinition
                    | AstType::AccessorProperty
                    | AstType::TSEnumMember
                    | AstType::Function
                    | AstType::TSFunctionType
                    | AstType::TSConstructorType
                    | AstType::TSMethodSignature
                    | AstType::TSCallSignatureDeclaration
                    | AstType::TSConstructSignatureDeclaration,
                )) => true,
                Some((_, AstType::TSTypeAliasDeclaration)) => !locator.first_is_type,
                _ => false,
            }
        }
        // The order and the pairs of a class member's modifiers, which each reader checks its way.
        number if modifiers::rules(reader).contains(&number) => {
            modifiers::accepted(start, reader, heads, visit)
        }
        _ => false,
    }
}

/// Where acorn stops for `error`, in the part whose text is `text`, whose tokens are `tokens`,
/// followed by the token after the part that ended it, and whose tree `visit` walks, if oxc made
/// one: at the keyword of a type assertion, which acorn does not read, before an arrow after a
/// line break, whose head it reads as an expression, or after a number it reads shorter, so that
/// the expression before ends there. `None` for any other error, which oxc reports in its own
/// words.
#[cold]
pub(crate) fn acorn_stop(
    error: &OxcDiagnostic,
    text: &str,
    (tokens, next): (&[Token], Option<Token>),
    visit: Option<impl FnOnce(&mut Locator)>,
) -> Option<AcornStop> {
    let label = error.labels.first()?;
    let (start, end) = (label.offset(), label.offset() + label.len());
    let stop = |at| Some(AcornStop { at, head: None });
    let read = || tokens.iter().copied().chain(next);
    if error.code.scope.as_deref() != Some("TS") {
        return stops_after_number(error, text, start, read()).and_then(stop);
    }
    match error.code.number.as_deref()? {
        // tsc labels a statement's lone name that a token follows; acorn stops at the token.
        "1434" | "1435" => read()
            .find(|token| token.start() >= end)
            .and_then(|t| stop(t.start())),
        // oxc labels a type assertion's keyword, which acorn does not read.
        "8016" | "8037" => stop(start),
        "1200" => visit.map_or_else(
            || stop(start),
            |visit| arrow_head(start, visit).map(|head| head.stop(start, tokens, false)),
        ),
        _ => None,
    }
}

/// The head of the arrow whose `=>` is at `label`, in the tree `visit` walks.
pub(crate) fn arrow_head(label: u32, visit: impl FnOnce(&mut Locator)) -> Option<ArrowHead> {
    let mut locator = Locator::new(label, label, Find::ArrowHead);
    visit(&mut locator);
    locator.arrow
}

/// The place in `diagnostics` of the arrow after a line break whose head holds the `this` that
/// the one at `first` is about, if it is: acorn reads that head as an expression.
pub(crate) fn arrow_around_this(
    diagnostics: &[OxcDiagnostic],
    first: usize,
    visit: impl Fn(&mut Locator),
) -> Option<usize> {
    if typescript_code(&diagnostics[first]) != Some(2730) {
        return None;
    }
    let this = diagnostics[first].labels.first()?.offset();
    (first + 1..diagnostics.len()).find(|&index| {
        let error = &diagnostics[index];
        typescript_code(error) == Some(1200)
            && (error.labels.first())
                .and_then(|label| arrow_head(label.offset(), &visit))
                .is_some_and(|head| head.parameters.contains_inclusive(Span::empty(this)))
    })
}

/// Whether acorn reads the rest element whose `?` is `question..end` as an optional one.
fn optional_rest(question: u32, end: u32, visit: impl FnOnce(&mut Locator)) -> bool {
    let mut locator = Locator::new(question, end, Find::OptionalRest);
    visit(&mut locator);
    let around = locator.rest;
    let Some((_, holder)) = around.rest else {
        return false;
    };
    match (holder, around.reading) {
        // acorn reads an object pattern's rest as a name, which ends before the `?`.
        (Holder::Object, _) => false,
        (_, Reading::Type) | (Holder::Parameters, Reading::Arrow { is_async: false }) => true,
        (_, Reading::Arrow { .. }) => false,
        (_, Reading::Binding) => around.ambient,
    }
}

/// The walk for a name oxc labels at `first` and declares again at `second`.
fn redeclared(first: (u32, u32), second: (u32, u32), visit: impl FnOnce(&mut Locator)) -> Locator {
    let first = Span::new(first.0, first.1);
    let mut locator = Locator::new(second.0, second.1, Find::Redeclared(first));
    visit(&mut locator);
    locator
}
