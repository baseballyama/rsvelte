//! What an editor offers for the abbreviation being typed.

use rsvelte_emmet::{Completion, is_tag, stops};

use crate::settings::Settings;
use crate::vendor::data;
use crate::{Place, expand, extract};

/// The expansions of the abbreviation of `line` that ends at byte `offset`, typed at `place`: of
/// the user's snippets whose names it starts, and its own.
#[must_use]
pub fn complete(line: &str, offset: usize, place: Place, settings: &Settings) -> Vec<Completion> {
    let Some(found) = extract::abbreviation(line, offset) else {
        return Vec::new();
    };
    let abbreviation = &line[found.clone()];
    let Some(expansion) = whole(abbreviation, place, settings) else {
        return Vec::new();
    };
    // A long one that starts a property's name is that name being typed.
    if abbreviation.len() > 4
        && data::STRINGS
            .iter(data::PROPERTIES)
            .any(|name| name.starts_with(abbreviation))
    {
        return Vec::new();
    }
    let lower = abbreviation.to_ascii_lowercase();
    let mut items: Vec<Completion> = (settings.snippets.own())
        .filter(|name| name.starts_with(&lower))
        .filter_map(|name| {
            let expansion = expand(
                &format!("{abbreviation}{}", &name[lower.len()..]),
                place,
                settings,
            )?;
            Some(Completion::new(name.to_owned(), found.clone(), &expansion))
        })
        .collect();
    let mut own = Completion::new(stops::removed(&expansion), found, &expansion);
    own.filter_text = Some(abbreviation.to_owned());
    let is_known = items.iter().any(|item| item.snippet == own.snippet);
    // A name that is not in the expansion, as `width` in `widows`, is one being typed.
    if !is_known
        && (abbreviation.contains(|c: char| c.is_ascii_digit()) || comes_in(&lower, &own.label))
    {
        items.push(own);
    }
    items
}

/// The expansion of `abbreviation`, unless it is only what is typed with a `;`.
fn whole(abbreviation: &str, place: Place, settings: &Settings) -> Option<String> {
    if !is_abbreviation(abbreviation) {
        return None;
    }
    if "!important".starts_with(abbreviation) {
        return Some("!important".to_owned());
    }
    let expansion =
        expand(abbreviation, place, settings).filter(|expansion| !expansion.is_empty())?;
    let Settings { between, after, .. } = settings;
    // `color:` is typed up to the value.
    let from = abbreviation.len().saturating_sub(between.len());
    let end = (between.chars().next())
        .and_then(|first| abbreviation[from..].find(first))
        .map_or(abbreviation.len(), |at| from + at);
    let is_name = expansion == format!("{}{between}${{0}}{after}", &abbreviation[..end]);
    let typed = expansion.split_whitespace().collect::<String>();
    (!is_name && typed != format!("{abbreviation}{after}")).then_some(expansion)
}

/// Whether `text` starts as an abbreviation of a style sheet, and is no element with an id.
fn is_abbreviation(text: &str) -> bool {
    if let Some(color) = text.strip_prefix('#') {
        return (1..=6).contains(&color.len())
            && color.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    if let Some((name, _)) = text.split_once('#')
        && (name == "lorem" || is_tag(name))
    {
        return false;
    }
    text.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '!' | '@'))
}

/// Whether the characters of `abbreviation`, in lower case, come in a line of `text` in their
/// order.
fn comes_in(abbreviation: &str, text: &str) -> bool {
    text.lines().any(|line| {
        let mut rest = line.bytes();
        (abbreviation
            .bytes()
            .filter(|byte| !matches!(byte, b'(' | b')')))
        .all(|wanted| rest.any(|byte| byte.to_ascii_lowercase() == wanted))
    })
}
