//! Writes the properties of an abbreviation.

use std::fmt::Write as _;

use crate::parse::{Node, Term, Value};
use crate::settings::Settings;
use crate::tokens::Color;

pub(crate) fn printed(nodes: &[Node], settings: &Settings) -> String {
    let mut out = String::new();
    for (index, node) in nodes.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let important = if node.is_important { "!important" } else { "" };
        if let Some(name) = &node.name {
            out.push_str(name);
            out.push_str(&settings.between);
            if node.values.is_empty() {
                out.push_str("${0}");
            }
            write_values(&node.values, settings, &mut out);
            if node.is_important {
                out.push(' ');
            }
            out.push_str(important);
            out.push_str(&settings.after);
        } else {
            for term in node.values.iter().flatten() {
                write_term(term, settings, &mut out);
            }
            if node.is_important && !node.values.is_empty() {
                out.push(' ');
            }
            out.push_str(important);
        }
    }
    out
}

pub(crate) fn term(term: &Term, settings: &Settings) -> String {
    let mut out = String::new();
    write_term(term, settings, &mut out);
    out
}

fn write_values(values: &[Value], settings: &Settings, out: &mut String) {
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        for (index, term) in value.iter().enumerate() {
            if index > 0 && !matches!(term, Term::Field { is_glued: true, .. }) {
                out.push(' ');
            }
            write_term(term, settings, out);
        }
    }
}

fn write_term(term: &Term, settings: &Settings, out: &mut String) {
    match term {
        Term::Literal(text) | Term::CustomProperty(text) | Term::Quoted(text) => out.push_str(text),
        Term::Number(number) => {
            out.push_str(&decimal(number.value, 4));
            out.push_str(&number.unit);
        }
        Term::Color(color) => write_color(*color, settings, out),
        Term::Field {
            number,
            name,
            after,
            ..
        } => {
            out.push_str("${");
            if let Some(number) = number {
                // Writing to a `String` cannot fail.
                _ = write!(out, "{number}");
            }
            if number.is_some() && !name.is_empty() {
                out.push(':');
            }
            out.push_str(name);
            out.push('}');
            out.push_str(after);
        }
        Term::Call { name, arguments } => {
            out.push_str(name);
            out.push('(');
            write_values(arguments, settings, out);
            out.push(')');
        }
    }
}

fn write_color(color: Color, settings: &Settings, out: &mut String) {
    let Color {
        red,
        green,
        blue,
        alpha,
    } = color;
    let parts = [red, green, blue];
    if parts == [0; 3] && alpha == 0.0 {
        out.push_str("transparent");
    } else if alpha < 1.0 {
        let alpha = decimal(alpha, 8);
        _ = write!(out, "rgba({red}, {green}, {blue}, {alpha})");
    } else if settings.has_short_colors && parts.iter().all(|part| part % 17 == 0) {
        _ = write!(out, "#{:x}{:x}{:x}", red / 17, green / 17, blue / 17);
    } else {
        _ = write!(out, "#{red:02x}{green:02x}{blue:02x}");
    }
}

/// `value` with at most `digits` after the point.
fn decimal(value: f64, digits: usize) -> String {
    let fixed = format!("{value:.digits$}");
    fixed.trim_end_matches('0').trim_end_matches('.').to_owned()
}
