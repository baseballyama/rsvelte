//! What an editor sets of Emmet, with the defaults Visual Studio Code gives.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::vendor::data;

/// The settings of the markup abbreviations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Whether the snippets that start with what is typed are offered too.
    pub suggest_snippets: bool,
    pub variables: HashMap<String, String>,
    pub snippets: Snippets,
    pub output: Output,
}

/// The snippets, each an abbreviation of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snippets {
    /// The user's, which win over Emmet's.
    own: Vec<(String, String)>,
}

/// How an expansion is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub tag_case: Case,
    pub attribute_case: Case,
    pub quotes: Quotes,
    /// Whether elements go on lines of their own.
    pub format: bool,
    /// The elements whose children are not indented.
    pub unindented: Vec<String>,
    /// The elements that go on several lines even without content.
    pub always_open: Vec<String>,
    /// How many inline elements beside each other go on lines of their own; 0 for no number.
    pub inline_break: usize,
    /// Whether a boolean attribute is written without a value.
    pub compact_booleans: bool,
    /// Whether an abbreviation's attributes go before its snippet's.
    pub reverse_attributes: bool,
    pub void_end: VoidEnd,
    /// The filters each abbreviation takes.
    pub filters: Filters,
    /// What goes between a block and its element in a class name.
    pub element_separator: String,
    /// What goes between a block or element and its modifier in a class name.
    pub modifier_separator: String,
    /// The attributes an element is commented for.
    pub commented: Vec<String>,
    pub comment_before: String,
    pub comment_after: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Case {
    #[default]
    AsWritten,
    Lower,
    Upper,
}

/// The quotes around an attribute's value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quotes {
    #[default]
    Double,
    Single,
}

/// What a `|` suffix of an abbreviation adds to its expansion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    /// `|bem`: class names such as `-element` and `_modifier` are completed with their block's.
    pub block_element_modifier: bool,
    /// `|c`: an element with an id or a class is followed by a comment that names it.
    pub comment: bool,
}

/// How the tag of an element without content ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoidEnd {
    /// `<br>`
    #[default]
    Plain,
    /// `<br />`
    SpacedSlash,
    /// `<br/>`
    Slash,
}

impl Default for Output {
    fn default() -> Self {
        Self {
            tag_case: Case::default(),
            attribute_case: Case::default(),
            quotes: Quotes::default(),
            format: true,
            unindented: vec!["html".to_owned()],
            always_open: vec!["body".to_owned()],
            inline_break: 0,
            compact_booleans: false,
            reverse_attributes: false,
            void_end: VoidEnd::default(),
            filters: Filters::default(),
            element_separator: "__".to_owned(),
            modifier_separator: "_".to_owned(),
            commented: vec!["id".to_owned(), "class".to_owned()],
            comment_before: String::new(),
            comment_after: "\n<!-- /[#ID][.CLASS] -->".to_owned(),
        }
    }
}

impl Case {
    pub(crate) fn apply(self, text: &str) -> String {
        match self {
            Self::AsWritten => text.to_owned(),
            Self::Lower => text.to_lowercase(),
            Self::Upper => text.to_uppercase(),
        }
    }
}

static EMMETS: LazyLock<HashMap<&str, &str>> =
    LazyLock::new(|| data::STRINGS.pairs(data::SNIPPETS).collect());

impl Snippets {
    /// Adds the user's snippet `abbreviation` under each of `names`, which `|` separates; it wins
    /// over an earlier one.
    pub fn add(&mut self, names: &str, abbreviation: &str) {
        // Emmet 1 wrote a snippet as the markup it gives, which now goes in a text.
        let abbreviation = if abbreviation.starts_with('<') && abbreviation.ends_with('>') {
            format!("{{{abbreviation}}}")
        } else {
            abbreviation.to_owned()
        };
        for name in names.split('|') {
            match self.own.iter_mut().find(|(own, _)| own == name) {
                Some((_, own)) => own.clone_from(&abbreviation),
                None => self.own.push((name.to_owned(), abbreviation.clone())),
            }
        }
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        (self.own.iter())
            .find(|(own, _)| own == name)
            .map(|(_, abbreviation)| abbreviation.as_str())
            .or_else(|| EMMETS.get(name).copied())
    }

    /// Every snippet's name, Emmet's first.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        let own = (self.own.iter())
            .map(|(name, _)| name.as_str())
            .filter(|name| !EMMETS.contains_key(name));
        (data::SNIPPETS.iter())
            .map(|&(name, _)| data::STRINGS.get(name))
            .chain(own)
    }
}

impl Settings {
    /// The value of a variable, or its name where it has none.
    pub(crate) fn variable<'a>(&'a self, name: &'a str) -> &'a str {
        if let Some(value) = self.variables.get(name) {
            return value;
        }
        (data::VARIABLES.iter())
            .find(|&&(known, _)| data::STRINGS.is(known, name))
            .map_or(name, |&(_, value)| data::STRINGS.get(value))
    }
}
