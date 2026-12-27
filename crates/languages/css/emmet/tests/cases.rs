//! The crate's completions beside those of the official Emmet, which `oracle emmet-cases` writes.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use rsvelte_stylesheet_emmet::configuration::{Configuration, Files};
use rsvelte_stylesheet_emmet::settings::{Language, Settings};
use rsvelte_stylesheet_emmet::{Place, complete};

/// What is offered for the case `written`, as the oracle writes it.
fn offered(written: &str, settings: &Settings) -> String {
    let line = written.replacen('¦', "", 1);
    let offset = written.find('¦').unwrap_or(line.len());
    let mut out = String::new();
    for item in complete(&line, offset, Place::Property, settings) {
        let characters = |end: usize| line[..end].encode_utf16().count();
        let range = format!(
            "{}-{}",
            characters(item.replaced.start),
            characters(item.replaced.end)
        );
        let fields = [
            item.label,
            range,
            item.sort_text.unwrap_or_default(),
            item.filter_text.unwrap_or_default(),
            item.snippet,
            item.documentation,
        ];
        let fields = fields.map(|field| serde_json::to_string(&field).expect("a string"));
        writeln!(out, "\t{}", fields.join(" ")).expect("writes to a string");
    }
    out
}

/// Where the cases `name` differ from the official ones, offered with the settings beside them.
fn differences(directory: &Path, name: &str) -> String {
    let read = |suffix: &str| fs::read_to_string(directory.join(format!("{name}{suffix}")));
    let json = read(".json").expect("reads the settings");
    let configuration: Configuration = serde_json::from_str(&json).expect("settings");
    let mut files = Files::default();
    if let Ok(snippets) = read(".snippets/snippets.json") {
        files.add_snippets(&snippets).expect("snippets");
    }
    let language = (Language::ALL.into_iter())
        .find(|language| name.starts_with(&format!("{}-", language.name())))
        .unwrap_or(Language::Standard);
    let settings = configuration.settings(&files, language);
    let expected = read(".expected.txt").expect("reads what is expected");
    let mut lines = expected.split_inclusive('\n').peekable();
    let mut report = String::new();
    for case in read(".txt").expect("reads the cases").lines() {
        assert_eq!(lines.next().map(str::trim_end), Some(case), "in order");
        let items = std::iter::from_fn(|| lines.next_if(|line| line.starts_with('\t')));
        let official: String = items.collect();
        let ours = offered(case, &settings);
        if ours != official {
            write!(report, "{name}: {case}\n-{official}+{ours}").expect("writes to a string");
        }
    }
    report
}

#[test]
fn offers_what_emmet_does() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases");
    let mut count = 0;
    let mut report = String::new();
    for entry in fs::read_dir(&directory).expect("the cases") {
        let name = entry.expect("a case").file_name();
        let name = name.to_str().expect("a name in UTF-8");
        if let Some(name) = name.strip_suffix(".expected.txt") {
            count += 1;
            report.push_str(&differences(&directory, name));
        }
    }
    assert!(count > 0, "there are cases");
    assert!(report.is_empty(), "{report}");
}

fn labels(line: &str, place: Place) -> Vec<String> {
    let settings = Settings::new(Language::Standard);
    (complete(line, line.len(), place, &settings).into_iter())
        .map(|item| item.label)
        .collect()
}

#[test]
fn a_unit_stays_at_its_number() {
    // The official Emmet writes `0 s`.
    assert_eq!(
        labels("animdur", Place::Property),
        ["animation-duration: 0s;"]
    );
}

#[test]
fn a_value_takes_no_property() {
    assert_eq!(labels("color: r", Place::Value), Vec::<String>::new());
    assert_eq!(labels("color: @m", Place::Value), Vec::<String>::new());
    assert_eq!(labels("color: #f", Place::Value), ["#fff"]);
}

#[test]
fn a_dash_starts_no_abbreviation() {
    // The official Emmet offers `m10` in the place of `-m10`.
    assert_eq!(labels("-m10", Place::Property), Vec::<String>::new());
}
