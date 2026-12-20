//! The colors of a component's style sheet and the ways to write each, as the official Svelte
//! language server's CSS part finds and offers them.
//!
//! The server reads a color from a hex color, from a color name in a value, and from `rgb()`,
//! `hsl()`, `hwb()`, `lab()`, `lch()`, `oklab()` or `oklch()` with three or four plain numbers.

use std::fmt::Write as _;

use oxc_syntax::number::ToJsString;
use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_stylesheet_syntax::StyleSheet;

use super::facts::COLORS;
use super::nodes::{Kind, NodeId, Nodes};

mod spaces;

/// The identifier of the task that writes the colors of a style sheet.
pub const TASK: &str = "svelte.css-colors/default";

/// A color, each part from 0 to 1 when the server reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

/// Each color of the style sheet `sheet` in `text` and where it is, in document order.
#[must_use]
pub fn colors(sheet: &StyleSheet, text: &str) -> Vec<(Span, Color)> {
    let nodes = Nodes::new(sheet, text);
    (nodes.walk())
        .filter_map(|id| {
            let span = nodes.get(id).span?;
            Some((span, color(&nodes, id, text)?))
        })
        .collect()
}

/// The ways the server offers to write `color`, in its order.
#[must_use]
pub fn presentations(color: Color) -> Vec<String> {
    #[expect(
        clippy::float_cmp,
        reason = "the server writes the alpha unless it is exactly 1"
    )]
    let opaque = color.alpha == 1.0;
    let alpha = javascript(color.alpha);
    let [red, green, blue] = [color.red, color.green, color.blue].map(|c| spaces::round(c * 255.0));
    let mut out = Vec::with_capacity(8);
    out.push(if opaque {
        format!(
            "rgb({}, {}, {})",
            javascript(red),
            javascript(green),
            javascript(blue)
        )
    } else {
        format!(
            "rgba({}, {}, {}, {alpha})",
            javascript(red),
            javascript(green),
            javascript(blue)
        )
    });
    let mut hex = format!("#{}{}{}", hex(red), hex(green), hex(blue));
    if !opaque {
        hex.push_str(&self::hex(spaces::round(color.alpha * 255.0)));
    }
    out.push(hex);
    let percent = |part: f64| javascript(spaces::round(part * 100.0));
    let (hue, saturation, lightness) = spaces::hsl(color);
    let (hue, saturation, lightness) = (javascript(hue), percent(saturation), percent(lightness));
    out.push(if opaque {
        format!("hsl({hue}, {saturation}%, {lightness}%)")
    } else {
        format!("hsla({hue}, {saturation}%, {lightness}%, {alpha})")
    });
    let (hue, white, black) = spaces::hwb(color);
    let label = format!(
        "hwb({} {}% {}%",
        javascript(hue),
        percent(white),
        percent(black)
    );
    out.push(with_alpha(label, opaque, &alpha));
    for (name, [l, a, b]) in [
        ("lab", spaces::lab(color)),
        ("lch", spaces::lch(color)),
        ("oklab", spaces::oklab(color)),
        ("oklch", spaces::oklch(color)),
    ] {
        let label = format!(
            "{name}({}% {} {}",
            javascript(l),
            javascript(a),
            javascript(b)
        );
        out.push(with_alpha(label, opaque, &alpha));
    }
    out
}

fn with_alpha(mut label: String, opaque: bool, alpha: &str) -> String {
    if !opaque {
        _ = write!(label, " / {alpha}");
    }
    label.push(')');
    label
}

/// `n` as JavaScript prints it.
fn javascript(n: f64) -> String {
    n.to_js_string()
}

/// `n` in hex as JavaScript's `toString(16)` prints a whole number, padded to two digits.
fn hex(n: f64) -> String {
    let digits = if n < 0.0 {
        format!("-{:x}", -n as i64)
    } else {
        format!("{:x}", n as i64)
    };
    if digits.len() == 2 {
        digits
    } else {
        format!("0{digits}")
    }
}

/// The color that node `id` writes, if it is one.
fn color(nodes: &Nodes, id: NodeId, text: &str) -> Option<Color> {
    let node = nodes.get(id);
    let source = node.span?.text(text);
    match node.kind {
        Kind::HexColor => from_hex(source),
        Kind::Function => function(nodes, id, text),
        Kind::Identifier => {
            let parent = node.parent.map(|parent| nodes.get(parent).kind);
            if parent.is_some_and(|kind| kind != Kind::Term) {
                return None;
            }
            let name = source.to_lowercase();
            let (_, hex) = COLORS.iter().find(|(color, _)| *color == name)?;
            from_hex(hex)
        }
        _ => None,
    }
}

/// The color a function such as `rgb(1 2 3 / 50%)` writes.
fn function(nodes: &Nodes, id: NodeId, text: &str) -> Option<Color> {
    let node = nodes.get(id);
    let name = node
        .children
        .iter()
        .find(|&&child| nodes.get(child).kind == Kind::Identifier)?;
    let name = nodes.get(*name).span?.text(text);
    let list = node
        .children
        .iter()
        .find(|&&child| nodes.get(child).kind == Kind::List);
    let mut values: &[NodeId] = list.map_or(&[], |&list| &nodes.get(list).children);
    let split;
    // One argument of values apart by spaces, the last perhaps `x / alpha`.
    if let [argument] = *values
        && let [expression] = nodes.get(argument).children[..]
        && nodes.get(expression).kind == Kind::Expression
    {
        values = &nodes.get(expression).children;
        if let [first, second, last] = *values
            && nodes.get(last).kind == Kind::BinaryExpression
            && let [left, operator, right] = nodes.get(last).children[..]
            && nodes.get(operator).span.map(|span| span.text(text)) == Some("/")
        {
            split = [first, second, left, right];
            values = &split;
        }
    }
    if !(3..=4).contains(&values.len()) {
        return None;
    }
    let source = |at: usize| {
        nodes
            .get(values[at])
            .span
            .map_or("", |span| span.text(text))
    };
    let signed = |at: usize, factor: f64| number(source(at), factor, -1.0);
    let number = |at: usize, factor: f64| number(source(at), factor, 0.0);
    let alpha = if values.len() == 4 {
        number(3, 1.0)?
    } else {
        1.0
    };
    let color = match name {
        "rgb" | "rgba" => Color {
            red: number(0, 255.0)?,
            green: number(1, 255.0)?,
            blue: number(2, 255.0)?,
            alpha,
        },
        "hsl" | "hsla" => {
            let h = angle(source(0))?;
            spaces::from_hsl(h, number(1, 100.0)?, number(2, 100.0)?, alpha)
        }
        "hwb" => {
            let h = angle(source(0))?;
            spaces::from_hwb(h, number(1, 100.0)?, number(2, 100.0)?, alpha)
        }
        "lab" => {
            let lightness = number(0, 100.0)? * 100.0;
            let (a, b) = (signed(1, 125.0)? * 125.0, signed(2, 125.0)? * 125.0);
            spaces::from_lab(lightness, a, b, alpha)
        }
        "lch" => {
            let (lightness, chroma) = (number(0, 100.0)? * 100.0, number(1, 230.0)? * 230.0);
            spaces::from_lch(lightness, chroma, angle(source(2))?, alpha)
        }
        "oklab" => {
            let lightness = number(0, 1.0)?;
            let (a, b) = (signed(1, 0.4)? * 0.4, signed(2, 0.4)? * 0.4);
            spaces::from_oklab(lightness, a, b, alpha)
        }
        "oklch" => {
            let (lightness, chroma) = (number(0, 1.0)?, number(1, 0.4)? * 0.4);
            spaces::from_oklch(lightness, chroma, angle(source(2))?, alpha)
        }
        _ => return None,
    };
    Some(color)
}

/// The color of `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
fn from_hex(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?.as_bytes();
    let digit = |at: usize| char::from(digits[at]).to_digit(16).unwrap_or(0);
    let short = |at: usize| f64::from(digit(at) * 17) / 255.0;
    let long = |at: usize| f64::from(digit(at) * 16 + digit(at + 1)) / 255.0;
    let color = match digits.len() {
        3 => Color {
            red: short(0),
            green: short(1),
            blue: short(2),
            alpha: 1.0,
        },
        4 => Color {
            red: short(0),
            green: short(1),
            blue: short(2),
            alpha: short(3),
        },
        6 => Color {
            red: long(0),
            green: long(2),
            blue: long(4),
            alpha: 1.0,
        },
        8 => Color {
            red: long(0),
            green: long(2),
            blue: long(4),
            alpha: long(6),
        },
        _ => return None,
    };
    Some(color)
}

/// A plain number or percentage over `factor` (a percentage over 100), if it is from `lowest`
/// to 1.
fn number(text: &str, factor: f64, lowest: f64) -> Option<f64> {
    let (digits, factor) = text
        .strip_suffix('%')
        .map_or((text, factor), |digits| (digits, 100.0));
    let value = plain_number(digits)? / factor;
    (lowest..=1.0).contains(&value).then_some(value)
}

/// A hue in degrees, from a number with an optional unit, or `none`.
fn angle(text: &str) -> Option<f64> {
    if text == "none" {
        return Some(0.0);
    }
    let unit_start = text
        .rfind(|c: char| c.is_ascii_digit())
        .map_or(0, |at| at + 1);
    let (digits, unit) = text.split_at(unit_start);
    let value = plain_number(digits)?;
    // The server matches the unit in any case but converts only one in lowercase.
    let factor = match unit {
        "grad" => 0.9,
        "rad" => 360.0 / 2.0 / std::f64::consts::PI,
        "turn" => 360.0,
        _ if ["", "deg", "rad", "grad", "turn"]
            .iter()
            .any(|known| unit.eq_ignore_ascii_case(known)) =>
        {
            return Some(value % 360.0);
        }
        _ => return None,
    };
    Some((value * factor) % 360.0)
}

/// The value of an optional sign, then digits with at most one `.` that digits follow.
fn plain_number(text: &str) -> Option<f64> {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or(("", unsigned));
    let digits = |part: &str| part.bytes().all(|c| c.is_ascii_digit());
    if fraction.is_empty() || !digits(whole) || !digits(fraction) {
        return None;
    }
    text.parse().ok()
}

pub(crate) struct StylesheetColors;

impl Task for StylesheetColors {
    fn identifier(&self) -> &'static str {
        TASK
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        let component = match rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript(context) {
            Ok(component) => component,
            Err(error) => return out.diagnostics.push(error.clone()),
        };
        let text = context.source_text();
        match super::of(component, text) {
            Ok(sheet) => {
                let listed = sheet.map_or_else(String::new, |sheet| listed(sheet, text));
                out.file("colors.txt", listed);
            }
            Err(error) => out.diagnostics.push(error),
        }
    }
}

/// Each color a line: its range, its parts, then each way to write it, apart by tabs.
fn listed(sheet: &StyleSheet, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let at = |byte: u32| {
        let at = lines.line_column(byte);
        format!("{}:{}", at.line - 1, at.column)
    };
    let mut out = String::new();
    for (span, color) in colors(sheet, text) {
        let parts = [color.red, color.green, color.blue, color.alpha].map(javascript);
        _ = write!(
            out,
            "{}-{} {}",
            at(span.start_offset),
            at(span.end_offset),
            parts.join(" ")
        );
        for way in presentations(color) {
            _ = write!(out, "\t{way}");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests;
