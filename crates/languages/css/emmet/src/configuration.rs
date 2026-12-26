//! The editor's `emmet` settings for style sheets, under Visual Studio Code's names, and the
//! user's snippets.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::settings::{Language, Settings};
use crate::snippets::Snippets;

/// The settings as the editor gives them.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Configuration {
    preferences: Preferences,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Preferences {
    #[serde(rename = "css.intUnit")]
    whole_unit: Option<String>,
    #[serde(rename = "css.floatUnit")]
    fraction_unit: Option<String>,
    #[serde(rename = "css.unitAliases")]
    unit_aliases: Option<String>,
    #[serde(rename = "css.color.short")]
    has_short_colors: Option<bool>,
    #[serde(rename = "css.fuzzySearchMinScore")]
    least_likeness: Option<f64>,
    #[serde(rename = "css.valueSeparator")]
    standard_between: Option<String>,
    #[serde(rename = "css.propertyEnd")]
    standard_after: Option<String>,
    #[serde(rename = "scss.valueSeparator")]
    scss_between: Option<String>,
    #[serde(rename = "scss.propertyEnd")]
    scss_after: Option<String>,
    #[serde(rename = "less.valueSeparator")]
    less_between: Option<String>,
    #[serde(rename = "less.propertyEnd")]
    less_after: Option<String>,
    #[serde(rename = "sass.valueSeparator")]
    indented_between: Option<String>,
    #[serde(rename = "sass.propertyEnd")]
    indented_after: Option<String>,
}

/// The snippets of the user's files.
#[derive(Debug, Default)]
pub struct Files {
    standard: BTreeMap<String, String>,
    /// Those of one other language, which win over the standard ones there.
    others: Vec<(Language, BTreeMap<String, String>)>,
}

impl Files {
    /// Reads the text of a `snippets.json` without comments, over the files read before.
    ///
    /// # Errors
    ///
    /// Where it does not read as one.
    pub fn add_snippets(&mut self, json: &str) -> Result<(), serde_json::Error> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct File {
            #[serde(rename = "css")]
            standard: Section,
            scss: Section,
            less: Section,
            #[serde(rename = "sass")]
            indented: Section,
        }
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Section {
            snippets: BTreeMap<String, String>,
        }
        let file: File = serde_json::from_str(json)?;
        self.standard.extend(file.standard.snippets);
        for (language, section) in [
            (Language::Scss, file.scss),
            (Language::Less, file.less),
            (Language::Indented, file.indented),
        ] {
            self.others.push((language, section.snippets));
        }
        Ok(())
    }

    fn snippets(&self, language: Language) -> Snippets {
        let mut own = self.standard.clone();
        for (_, snippets) in self.others.iter().filter(|(of, _)| *of == language) {
            own.extend(snippets.clone());
        }
        Snippets::with(&own)
    }
}

impl Configuration {
    /// How the abbreviations of `language` are offered with the user's `files`.
    #[must_use]
    pub fn settings(&self, files: &Files, language: Language) -> Settings {
        let given = &self.preferences;
        let mut settings = Settings::new(language);
        settings.snippets = files.snippets(language);
        let (between, after) = match language {
            Language::Standard => (&given.standard_between, &given.standard_after),
            Language::Scss => (&given.scss_between, &given.scss_after),
            Language::Less => (&given.less_between, &given.less_after),
            Language::Indented => (&given.indented_between, &given.indented_after),
        };
        for (setting, given) in [
            (&mut settings.between, between),
            (&mut settings.after, after),
            (&mut settings.whole_unit, &given.whole_unit),
            (&mut settings.fraction_unit, &given.fraction_unit),
        ] {
            if let Some(given) = given {
                setting.clone_from(given);
            }
        }
        let aliases = given.unit_aliases.as_deref().unwrap_or_default();
        for alias in aliases.split(',') {
            if let Some((name, unit)) = alias.split_once(':')
                && !name.trim().is_empty()
                && !unit.is_empty()
            {
                (settings.unit_aliases).insert(name.trim().to_owned(), unit.to_owned());
            }
        }
        settings.has_short_colors = given.has_short_colors.unwrap_or(settings.has_short_colors);
        settings.least_likeness = given.least_likeness.unwrap_or(settings.least_likeness);
        settings
    }
}
