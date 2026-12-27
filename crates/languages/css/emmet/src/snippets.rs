//! The snippets of a style sheet, and which of them an abbreviation stands for.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use crate::parse::{self, Term, Value};
use crate::vendor::data;

/// Emmet's snippets with the user's over them, by name.
#[derive(Clone, Debug, PartialEq)]
pub struct Snippets {
    /// In the order of their names.
    all: Arc<[Snippet]>,
    own: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Snippet {
    pub(crate) name: String,
    pub(crate) body: Body,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Body {
    /// Any text with tab stops, such as an at-rule.
    Text(String),
    Property(Property),
}

/// A property with the values it is most often given.
#[derive(Debug, PartialEq)]
pub(crate) struct Property {
    pub(crate) name: String,
    pub(crate) defaults: Vec<Vec<Value>>,
    /// The words of the values, with what each stands for.
    pub(crate) keywords: Vec<(String, Term)>,
    /// The snippets of the longer names, such as `background-color` for `background`.
    longer: Vec<usize>,
}

impl Default for Snippets {
    fn default() -> Self {
        static DEFAULT: LazyLock<Arc<[Snippet]>> =
            LazyLock::new(|| read(data::STRINGS.pairs(data::SNIPPETS).collect()).into());
        Self {
            all: Arc::clone(&DEFAULT),
            own: Vec::new(),
        }
    }
}

impl Snippets {
    /// The snippets with the user's `own`, each under its names with a `|` between them.
    #[must_use]
    pub fn with(own: &BTreeMap<String, String>) -> Self {
        if own.is_empty() {
            return Self::default();
        }
        let named = || {
            (own.iter())
                .flat_map(|(names, text)| names.split('|').map(move |name| (name, text.as_str())))
        };
        let mut all: BTreeMap<&str, &str> = data::STRINGS.pairs(data::SNIPPETS).collect();
        all.extend(named());
        Self {
            all: read(all).into(),
            own: named().map(|(name, _)| name.to_owned()).collect(),
        }
    }

    /// The names of the user's snippets.
    pub(crate) fn own(&self) -> impl Iterator<Item = &str> {
        self.own.iter().map(String::as_str)
    }

    /// The snippet whose name is the most like `name`, by at least `least`.
    pub(crate) fn find(&self, name: &str, least: f64) -> Option<&Snippet> {
        let names = self.all.iter().map(|snippet| snippet.name.as_str());
        best(name, names, least, true).map(|at| &self.all[at])
    }

    /// What `word` stands for as a value of `property`, if anything does.
    pub(crate) fn keyword(&self, word: &str, property: &Property) -> Option<Term> {
        let longer = (property.longer.iter()).filter_map(|&at| match &self.all[at].body {
            Body::Property(property) => Some(property),
            Body::Text(_) => None,
        });
        for property in std::iter::once(property).chain(longer) {
            let words = property.keywords.iter().map(|(word, _)| word.as_str());
            if let Some(at) = best(word, words, 0.0, false) {
                return Some(property.keywords[at].1.clone());
            }
        }
        best(word, data::STRINGS.iter(data::KEYWORDS), 0.0, false)
            .map(|at| Term::Literal(data::STRINGS.get(data::KEYWORDS[at]).to_owned()))
    }
}

fn read(snippets: BTreeMap<&str, &str>) -> Vec<Snippet> {
    let mut all: Vec<Snippet> = (snippets.into_iter())
        .map(|(name, text)| Snippet {
            name: name.to_owned(),
            body: property(text).map_or_else(|| Body::Text(text.to_owned()), Body::Property),
        })
        .collect();
    // Each snippet before the one at hand whose property its own goes on from, in the order of the
    // names: only a neighbor is one.
    let mut shorter: Vec<usize> = Vec::new();
    for at in 0..all.len() {
        let Body::Property(own) = &all[at].body else {
            continue;
        };
        while let Some(&last) = shorter.last() {
            let Body::Property(short) = &all[last].body else {
                break;
            };
            let rest = own.name.strip_prefix(short.name.as_str());
            if rest.is_some_and(|rest| rest.starts_with('-')) {
                break;
            }
            shorter.pop();
        }
        if let Some(&last) = shorter.last()
            && let Body::Property(short) = &mut all[last].body
        {
            short.longer.push(at);
        }
        shorter.push(at);
    }
    all
}

/// The property `text` is, such as `display:block|none`; `None` where it is any other text.
fn property(text: &str) -> Option<Property> {
    let is_name = |byte: &u8| byte.is_ascii_lowercase() || *byte == b'-';
    let length = text.bytes().take_while(|byte| is_name(byte)).count();
    let (name, rest) = text.split_at(length);
    let values = rest.trim_start();
    if name.is_empty() {
        return None;
    }
    let mut defaults = Vec::new();
    if !rest.is_empty() {
        let values = values.strip_prefix(':')?.trim_start().trim_end_matches(';');
        if values.is_empty() || values.contains(['\n', '\r', ';']) {
            return None;
        }
        for value in values.split('|') {
            defaults.push(parse::values(value.trim()).ok()?);
        }
    }
    let mut keywords: Vec<(String, Term)> = Vec::new();
    for term in defaults.iter().flatten().flatten() {
        let (word, term) = match term {
            Term::Literal(word) | Term::Call { name: word, .. } => (word.as_str(), term.clone()),
            Term::Field { name, .. } if !name.trim().is_empty() => {
                (name.trim(), Term::Literal(name.trim().to_owned()))
            }
            _ => continue,
        };
        match keywords.iter_mut().find(|(known, _)| known == word) {
            Some(known) => known.1 = term,
            None => keywords.push((word.to_owned(), term)),
        }
    }
    Some(Property {
        name: name.to_owned(),
        defaults,
        keywords,
        longer: Vec::new(),
    })
}

/// Which of `names` is the most like `wanted`, the last of several, by at least `least`.
fn best<'a>(
    wanted: &str,
    names: impl Iterator<Item = &'a str>,
    least: f64,
    may_be_longer: bool,
) -> Option<usize> {
    let mut found = None;
    let mut most = 0.0;
    for (at, name) in names.enumerate() {
        if wanted.eq_ignore_ascii_case(name) {
            return Some(at);
        }
        let score = likeness(wanted, name, may_be_longer);
        if score > 0.0 && score >= most {
            most = score;
            found = Some(at);
        }
    }
    found.filter(|_| most >= least)
}

/// How much `short` is like the other name `long`, about 1 at most: its bytes come in `long` in
/// their order, the first at the start, and count more the nearer to the start they are, or right
/// after a `-`. With `may_be_longer` some bytes of its end may be missing in `long`.
fn likeness(short: &str, long: &str, may_be_longer: bool) -> f64 {
    let (short, long) = (short.as_bytes(), long.as_bytes());
    let (Some(first), Some(start)) = (short.first(), long.first()) else {
        return 0.0;
    };
    if !first.eq_ignore_ascii_case(start) || (!may_be_longer && short.len() > long.len()) {
        return 0.0;
    }
    let most = short.len().max(long.len());
    let mut score = most;
    let mut matched = 1;
    let mut at = 1;
    while matched < short.len() {
        let rest = long.get(at..).unwrap_or_default();
        let next = rest
            .iter()
            .position(|byte| byte.eq_ignore_ascii_case(&short[matched]));
        let Some(skipped) = next else {
            if may_be_longer {
                break;
            }
            return 0.0;
        };
        at += skipped;
        let is_after_dash = skipped > 0 && long[at - 1] == b'-';
        score += most - if is_after_dash { matched } else { at };
        matched += 1;
    }
    // No name is long enough to lose anything.
    let real = |count: usize| f64::from(u32::try_from(count).unwrap_or(u32::MAX));
    let sum = |count: usize| real(count * (count + 1) / 2);
    let highest = sum(most) - sum(short.len().abs_diff(long.len()));
    real(score) * (real(matched) / real(most)) / highest
}
