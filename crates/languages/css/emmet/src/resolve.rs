//! Gives an abbreviation's property the name and the values of the snippet it stands for.

use crate::parse::{Node, Term, Value};
use crate::print;
use crate::settings::Settings;
use crate::snippets::{Body, Property, Snippets};
use crate::vendor::data;

/// The short name of a gradient.
const GRADIENT: &str = "lg";

pub(crate) fn resolve(node: &mut Node, settings: &Settings) {
    if !as_gradient(node)
        && let Some(name) = node.name.clone()
        && let Some(snippet) = settings.snippets.find(&name, settings.least_likeness)
    {
        match &snippet.body {
            Body::Property(property) => {
                as_property(node, &name, &snippet.name, property, settings);
            }
            Body::Text(text) => as_text(node, text),
        }
    }
    let Some(name) = &node.name else {
        return;
    };
    let has_units = !data::STRINGS.contains(data::UNITLESS, name);
    for term in node.values.iter_mut().flatten() {
        let Term::Number(number) = term else {
            continue;
        };
        if let Some(unit) = settings.unit_aliases.get(&number.unit) {
            number.unit.clone_from(unit);
        } else if number.unit.is_empty() && number.value != 0.0 && has_units {
            number.unit.clone_from(if number.has_point {
                &settings.fraction_unit
            } else {
                &settings.whole_unit
            });
        }
    }
}

/// Makes `node` a background with a gradient, where it is one.
fn as_gradient(node: &mut Node) -> bool {
    let arguments = match node.values.as_mut_slice() {
        [value] => match value.as_mut_slice() {
            [Term::Call { name, arguments }] if name == GRADIENT => Some(std::mem::take(arguments)),
            _ => None,
        },
        _ => None,
    };
    if arguments.is_none() && node.name.as_deref() != Some(GRADIENT) {
        return false;
    }
    let end = Term::Field {
        number: Some(0),
        name: String::new(),
        after: String::new(),
        is_glued: false,
    };
    node.name = Some("background-image".to_owned());
    node.values = vec![vec![Term::Call {
        name: "linear-gradient".to_owned(),
        arguments: arguments.unwrap_or_else(|| vec![vec![end]]),
    }]];
    true
}

/// Makes `node`, whose name is `typed`, the `property` of the snippet `name`. It stays as it is
/// where the end of `typed` is neither in `name` nor a value.
fn as_property(node: &mut Node, typed: &str, name: &str, property: &Property, settings: &Settings) {
    let rest = unmatched(typed, name);
    if !rest.is_empty() {
        if !node.values.is_empty() {
            return;
        }
        let Some(keyword) = settings.snippets.keyword(rest, property) else {
            return;
        };
        node.values.push(vec![keyword]);
    }
    node.name = Some(property.name.clone());
    if !node.values.is_empty() {
        for term in node.values.iter_mut().flatten() {
            as_keyword(term, property, &settings.snippets);
        }
    } else if let [first, others @ ..] = property.defaults.as_slice() {
        // Only one value of several is there to be typed over.
        node.values = if others.is_empty() || first.iter().any(has_field) {
            first.clone()
        } else {
            (first.iter())
                .map(|value| as_stops(value, &mut 1, settings))
                .collect()
        };
    }
}

fn as_keyword(term: &mut Term, property: &Property, snippets: &Snippets) {
    match term {
        Term::Literal(word) => {
            if let Some(keyword) = snippets.keyword(word, property) {
                *term = keyword;
            }
        }
        Term::Call { name, arguments } => {
            if let Some(Term::Call {
                name: whole,
                arguments: defaults,
            }) = snippets.keyword(name, property)
            {
                *name = whole;
                let given = arguments.len();
                arguments.extend(defaults.into_iter().skip(given));
            }
        }
        _ => {}
    }
}

/// Makes `node` the snippet `text`, with its values in the place of the first tab stops.
fn as_text(node: &mut Node, text: &str) {
    let mut values = std::mem::take(&mut node.values).into_iter().next();
    let mut given = values.iter_mut().flat_map(std::mem::take);
    let mut terms = Vec::new();
    let mut from = 0;
    for stop in rsvelte_emmet::stops::stops(text) {
        terms.push(Term::Literal(text[from..stop.range.start].to_owned()));
        terms.push(given.next().unwrap_or_else(|| Term::Field {
            number: stop.number.parse().ok(),
            name: stop.name.to_owned(),
            after: String::new(),
            is_glued: true,
        }));
        from = stop.range.end;
    }
    terms.push(Term::Literal(text[from..].to_owned()));
    node.name = None;
    node.values = vec![terms];
}

/// The end of `typed` from its first character that does not come in `name` after the others.
fn unmatched<'a>(typed: &'a str, name: &str) -> &'a str {
    let mut rest = name;
    for (at, typed_character) in typed.char_indices() {
        let Some(found) = rest.find(typed_character) else {
            return &typed[at..];
        };
        rest = &rest[found + typed_character.len_utf8()..];
    }
    ""
}

fn has_field(value: &Value) -> bool {
    value.iter().any(|term| match term {
        Term::Field { .. } => true,
        Term::Call { arguments, .. } => arguments.iter().any(has_field),
        _ => false,
    })
}

/// `value` with each of its terms as the name of a tab stop, numbered from `next`.
fn as_stops(value: &Value, next: &mut u32, settings: &Settings) -> Value {
    let mut stops = Vec::with_capacity(value.len());
    for term in value {
        if let Term::Field { .. } | Term::CustomProperty(_) = term {
            stops.push(term.clone());
            continue;
        }
        let number = Some(*next);
        *next += 1;
        let stop = |name: String| Term::Field {
            number,
            name,
            after: String::new(),
            is_glued: false,
        };
        stops.push(match term {
            Term::Call { name, arguments } => Term::Call {
                name: print::term(&stop(name.clone()), settings),
                arguments: (arguments.iter())
                    .map(|argument| as_stops(argument, next, settings))
                    .collect(),
            },
            _ => stop(print::term(term, settings)),
        });
    }
    stops
}
