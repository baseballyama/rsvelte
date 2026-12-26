//! What an editor offers for the abbreviation being typed.

use std::ops::Range;
use std::sync::LazyLock;

use regress::Regex;

use crate::lorem::Random;
use crate::settings::{Filters, Settings};
use crate::vendor::data;
use crate::{expand, extract, stops};

/// An expansion an editor offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub label: String,
    /// The bytes of the line it replaces.
    pub replaced: Range<usize>,
    /// The markup, with tab stops such as `${1}`.
    pub snippet: String,
    /// The markup as it looks, with a `|` for a tab stop.
    pub documentation: String,
    pub sort_text: Option<String>,
    /// What an editor matches the typed text against, when not the label.
    pub filter_text: Option<String>,
}

/// The expansions of the abbreviation of `line` that ends at byte `offset`, and of the elements
/// and snippets that start with its last name.
#[must_use]
pub fn complete(
    line: &str,
    offset: usize,
    settings: &Settings,
    random: &mut Random,
) -> Vec<Completion> {
    let (end, mut filters, suffix) = filtered(&line[..offset]);
    let always = settings.output.filters;
    filters.block_element_modifier |= always.block_element_modifier;
    filters.comment |= always.comment;
    let Some(found) = extract::abbreviation(line, end) else {
        return Vec::new();
    };
    let abbreviation = &line[found.clone()];
    let replaced = found.start..found.end + suffix.len();
    let mut offer = Offer {
        abbreviation,
        replaced,
        settings,
        filters,
        random,
    };
    let mut items = Vec::new();
    let mut whole = offer.whole();
    if let Some(whole) = &mut whole {
        whole.label.push_str(suffix);
    }
    let name = last_name(abbreviation);
    let elements = offer.starting_with(name, data::TAGS.iter().copied().chain(["lorem"]));
    let others =
        (settings.snippets.names()).filter(|name| settings.suggest_snippets && !is_element(name));
    let mut snippets = offer.starting_with(name, others);
    if let Some(mut whole) = whole {
        // An editor would sort the whole expansion after the snippets, or leave them out.
        if name.len() != abbreviation.len() && !snippets.is_empty() {
            whole.sort_text = Some(format!("0{}", whole.label));
            for snippet in &mut snippets {
                snippet.filter_text = Some(abbreviation.to_owned());
                snippet.sort_text = Some(format!("9{abbreviation}"));
            }
        }
        // `a:l` is a snippet being typed, not an element of that name.
        let is_unknown = whole.label.contains(':')
            && !(elements.is_empty() && snippets.is_empty())
            && whole.snippet == format!("<{0}>${{0}}</{0}>", whole.label);
        if !is_unknown {
            items.push(whole);
        }
    }
    items.extend(elements);
    items.extend(snippets);
    items
}

/// Where the abbreviation at the end of `line` ends before its `|` filters, and those filters.
fn filtered(line: &str) -> (usize, Filters, &str) {
    let mut filters = Filters::default();
    let mut end = line.len();
    for _ in 0..3 {
        let rest = &line[..end];
        let suffix = ["|bem", "|c", "|t"]
            .into_iter()
            .find(|suffix| rest.ends_with(suffix));
        match suffix {
            Some("|bem") => filters.block_element_modifier = true,
            Some("|c") => filters.comment = true,
            Some(_) => {}
            None => break,
        }
        end -= suffix.map_or(0, str::len);
    }
    (end, filters, &line[end..])
}

struct Offer<'a> {
    abbreviation: &'a str,
    replaced: Range<usize>,
    settings: &'a Settings,
    filters: Filters,
    random: &'a mut Random,
}

impl Offer<'_> {
    /// The markup `abbreviation` stands for, if it stands for any.
    fn expanded(&mut self, abbreviation: &str) -> Option<String> {
        expand(abbreviation, self.settings, self.filters, self.random)
            .filter(|expansion| !expansion.is_empty())
    }

    fn completion(&self, label: String, expansion: &str) -> Completion {
        Completion {
            label,
            replaced: self.replaced.clone(),
            snippet: stops::escaped(&stops::with_last(expansion)),
            documentation: stops::shown(expansion),
            sort_text: None,
            filter_text: None,
        }
    }

    /// The expansion of the whole abbreviation, unless it reads as a word of a text.
    fn whole(&mut self) -> Option<Completion> {
        let abbreviation = self.abbreviation;
        if !is_abbreviation(abbreviation) {
            return None;
        }
        let expansion = self.expanded(abbreviation)?;
        (!self.is_word(abbreviation, &expansion))
            .then(|| self.completion(abbreviation.to_owned(), &expansion))
    }

    /// The expansions of the abbreviation with each of `names` that starts with `typed`, its last
    /// name, in its place.
    fn starting_with<'n>(
        &mut self,
        typed: &str,
        names: impl Iterator<Item = &'n str>,
    ) -> Vec<Completion> {
        let lower = typed.to_lowercase();
        let abbreviation = self.abbreviation;
        names
            .filter_map(|name| name.strip_prefix(lower.as_str()))
            .filter(|rest| !rest.is_empty())
            .filter_map(|rest| {
                let expansion = self.expanded(&format!("{abbreviation}{rest}"))?;
                Some(self.completion(format!("{typed}{rest}"), &expansion))
            })
            .collect()
    }

    /// Whether `abbreviation` is most likely a word of a text: a name that no element or snippet
    /// has, which `expansion` writes as an element.
    fn is_word(&self, abbreviation: &str, expansion: &str) -> bool {
        let lower = abbreviation.to_lowercase();
        if is_element(&lower) || self.settings.snippets.get(abbreviation).is_some() {
            return false;
        }
        // A custom element's name has a `-` or a `:`.
        let doubled = abbreviation.contains("--") || abbreviation.contains("::");
        if abbreviation.contains(['-', ',', ':']) && !doubled && !abbreviation.ends_with(':') {
            return false;
        }
        // `div.` is a class being typed, but any other word ends a sentence.
        if let Some(word) = abbreviation.strip_suffix('.')
            && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b',')
        {
            return !word.is_empty() && !data::TAGS.contains(&word);
        }
        expansion.to_lowercase() == format!("<{lower}>${{1}}</{lower}>")
    }
}

fn is_element(name: &str) -> bool {
    name == "lorem" || data::TAGS.contains(&name)
}

/// The last name of `abbreviation`, after a `>` or a `+`, or all of it.
fn last_name(abbreviation: &str) -> &str {
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '-');
    let start = abbreviation.trim_end_matches(is_name).len();
    if start < abbreviation.len() && abbreviation[..start].ends_with(['>', '+']) {
        &abbreviation[start..]
    } else {
        abbreviation
    }
}

/// Whether `text` starts and is bracketed as an abbreviation: `(some words)` is not.
fn is_abbreviation(text: &str) -> bool {
    static BRACKETED: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(concat!(
            r"\{[^}{]*[()]+[^}{]*\}(?:[>+*^]|$)",
            r"|\(.*\)[>+*^]",
            r#"|\[[^\[\]()]+=".*"\]"#,
            r"|[>+*^]\(.*\)",
        ))
        .ok()
    });
    if text.starts_with('!') {
        return text.bytes().all(|byte| byte == b'!');
    }
    if text.contains(['(', ')'])
        && (BRACKETED.as_ref()).is_none_or(|bracketed| bracketed.find(text).is_none())
    {
        return false;
    }
    let starts =
        |c: char| c.is_ascii_alphabetic() || matches!(c, ',' | '(' | '[' | '#' | '.' | '{');
    text.starts_with(starts)
        && text.contains(|c: char| c.is_ascii_alphabetic() || matches!(c, ',' | '.'))
}
