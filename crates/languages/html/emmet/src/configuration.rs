//! The editor's `emmet` settings, under Visual Studio Code's names, and the files they name.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::settings::{Case, Filters, Output, Quotes, Settings, VoidEnd};

/// The settings as the editor gives them.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Configuration {
    show_expanded_abbreviation: Option<String>,
    show_abbreviation_suggestions: bool,
    /// Whether an editor marks what is offered as a snippet.
    pub show_suggestions_as_snippets: bool,
    exclude_languages: Vec<String>,
    /// The directories of the user's [`Files`].
    pub extensions_path: Names,
    variables: BTreeMap<String, String>,
    syntax_profiles: Profiles,
    preferences: Preferences,
}

/// What the files in the directories of [`Configuration::extensions_path`] add.
#[derive(Debug, Default)]
pub struct Files {
    variables: BTreeMap<String, String>,
    snippets: Vec<(String, String)>,
    profile: Option<Profile>,
}

/// Names in a list, or in one text with commas between them.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Names {
    List(Vec<String>),
    Text(String),
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Profiles {
    #[serde(rename = "html")]
    markup: Option<Profile>,
}

/// How a language is written: a profile's name, or its options under the names of either Emmet.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Profile {
    Named(String),
    Options(Box<ProfileOptions>),
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ProfileOptions {
    #[serde(alias = "tag_case")]
    tag_case: Option<String>,
    #[serde(alias = "attr_case")]
    attribute_case: Option<String>,
    #[serde(alias = "attr_quotes")]
    attribute_quotes: Option<String>,
    #[serde(alias = "tag_nl")]
    format: Option<Flag>,
    #[serde(alias = "inline_break")]
    inline_break: Option<usize>,
    #[serde(alias = "self_closing_tag")]
    self_closing_style: Option<Flag>,
    #[serde(alias = "compact_bool")]
    compact_boolean_attributes: Option<bool>,
    filters: Option<String>,
}

/// A switch that some values are words of, such as `decide` and `xhtml`.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Flag {
    Set(bool),
    Word(String),
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Preferences {
    #[serde(rename = "bem.elementSeparator")]
    element_separator: Option<String>,
    #[serde(rename = "bem.modifierSeparator")]
    modifier_separator: Option<String>,
    #[serde(rename = "filter.commentBefore")]
    comment_before: Option<String>,
    #[serde(rename = "filter.commentAfter")]
    comment_after: Option<String>,
    #[serde(rename = "filter.commentTrigger")]
    commented: Option<Names>,
    #[serde(rename = "format.noIndentTags")]
    unindented: Option<Names>,
    #[serde(rename = "format.forceIndentationForTags")]
    always_open: Option<Names>,
    #[serde(rename = "output.inlineBreak")]
    inline_break: Option<usize>,
    #[serde(rename = "output.reverseAttributes")]
    reverse_attributes: Option<bool>,
    #[serde(rename = "output.selfClosingStyle")]
    void_end: Option<String>,
    #[serde(rename = "profile.allowCompactBoolean")]
    compact_booleans: Option<bool>,
}

impl Default for Names {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl Names {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        let (list, text) = match self {
            Self::List(list) => (list.as_slice(), ""),
            Self::Text(text) => (&[][..], text.as_str()),
        };
        (list.iter().map(String::as_str))
            .chain(text.split(','))
            .map(str::trim)
            .filter(|name| !name.is_empty())
    }
}

impl Files {
    /// Reads the text of a `snippets.json` without comments, over the files read before.
    ///
    /// # Errors
    ///
    /// Where it does not read as one.
    pub fn add_snippets(&mut self, json: &str) -> Result<(), serde_json::Error> {
        #[derive(Deserialize)]
        #[serde(default)]
        #[derive(Default)]
        struct File {
            variables: BTreeMap<String, String>,
            #[serde(rename = "html")]
            markup: Language,
        }
        #[derive(Deserialize)]
        #[serde(default)]
        #[derive(Default)]
        struct Language {
            snippets: BTreeMap<String, String>,
        }
        let file: File = serde_json::from_str(json)?;
        self.variables.extend(file.variables);
        self.snippets.extend(file.markup.snippets);
        Ok(())
    }

    /// Reads the text of a `syntaxProfiles.json` without comments, over the files read before.
    ///
    /// # Errors
    ///
    /// Where it does not read as one.
    pub fn add_profiles(&mut self, json: &str) -> Result<(), serde_json::Error> {
        let file: Profiles = serde_json::from_str(json)?;
        self.profile = file.markup.or_else(|| self.profile.take());
        Ok(())
    }
}

impl Configuration {
    /// How markup abbreviations are offered with the user's `files`; `None` where they are not.
    #[must_use]
    pub fn settings(&self, files: Files) -> Option<Settings> {
        let excluded = |language: &String| matches!(language.as_str(), "html" | "svelte");
        if self.show_expanded_abbreviation.as_deref() == Some("never")
            || self.exclude_languages.iter().any(excluded)
        {
            return None;
        }
        let mut settings = Settings {
            suggest_snippets: self.show_abbreviation_suggestions,
            output: self.preferences.output(),
            ..Settings::default()
        };
        for (names, abbreviation) in &files.snippets {
            settings.snippets.add(names, abbreviation);
        }
        settings.variables.extend(files.variables);
        settings.variables.extend(self.variables.clone());
        match self
            .syntax_profiles
            .markup
            .as_ref()
            .or(files.profile.as_ref())
        {
            Some(Profile::Named(name)) if name == "xhtml" => {
                settings.output.void_end = VoidEnd::SpacedSlash;
            }
            Some(Profile::Options(options)) => options.apply(&mut settings.output),
            _ => {}
        }
        Some(settings)
    }
}

impl Preferences {
    fn output(&self) -> Output {
        let default = Output::default();
        let text = |set: &Option<String>, default| set.clone().unwrap_or(default);
        let names = |set: &Option<Names>, default| {
            (set.as_ref()).map_or(default, |names| names.iter().map(str::to_owned).collect())
        };
        Output {
            element_separator: text(&self.element_separator, default.element_separator),
            modifier_separator: text(&self.modifier_separator, default.modifier_separator),
            comment_before: text(&self.comment_before, default.comment_before),
            comment_after: text(&self.comment_after, default.comment_after),
            commented: names(&self.commented, default.commented),
            unindented: names(&self.unindented, default.unindented),
            always_open: names(&self.always_open, default.always_open),
            inline_break: self.inline_break.unwrap_or(default.inline_break),
            reverse_attributes: self.reverse_attributes.unwrap_or_default(),
            void_end: void_end(self.void_end.as_deref().unwrap_or_default()),
            compact_booleans: self.compact_booleans.unwrap_or_default(),
            ..default
        }
    }
}

impl ProfileOptions {
    fn apply(&self, output: &mut Output) {
        output.tag_case = case(self.tag_case.as_deref());
        output.attribute_case = case(self.attribute_case.as_deref());
        if self.attribute_quotes.as_deref() == Some("single") {
            output.quotes = Quotes::Single;
        }
        output.format = !matches!(self.format, Some(Flag::Set(false)));
        output.inline_break = self.inline_break.unwrap_or(output.inline_break);
        output.compact_booleans =
            (self.compact_boolean_attributes).unwrap_or(output.compact_booleans);
        match &self.self_closing_style {
            Some(Flag::Set(true)) => output.void_end = VoidEnd::Slash,
            Some(Flag::Set(false)) => output.void_end = VoidEnd::Plain,
            Some(Flag::Word(style)) => output.void_end = void_end(style),
            None => {}
        }
        let filters = self.filters.as_deref().unwrap_or_default();
        let has = |name| filters.split(',').any(|filter| filter.trim() == name);
        output.filters = Filters {
            block_element_modifier: has("bem"),
            comment: has("c"),
        };
    }
}

fn case(name: Option<&str>) -> Case {
    match name {
        Some("lower") => Case::Lower,
        Some("upper") => Case::Upper,
        _ => Case::AsWritten,
    }
}

fn void_end(style: &str) -> VoidEnd {
    match style {
        "xhtml" => VoidEnd::SpacedSlash,
        "xml" => VoidEnd::Slash,
        _ => VoidEnd::Plain,
    }
}
