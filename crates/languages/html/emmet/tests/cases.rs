//! The crate's completions beside those of the official Emmet, which `oracle emmet-cases` writes.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use rsvelte_markup_emmet::configuration::{Configuration, Files};
use rsvelte_markup_emmet::settings::Settings;
use rsvelte_markup_emmet::{Random, complete};

/// What is offered for each case of `cases`, as the oracle writes it.
fn offered(cases: &str, settings: &Settings) -> String {
    let mut out = String::new();
    for written in cases.lines().filter(|line| !line.is_empty()) {
        let line = written.replacen('¦', "", 1);
        let offset = written.find('¦').unwrap_or(line.len());
        writeln!(out, "{written}").expect("writes to a string");
        for item in complete(&line, offset, settings, &mut Random::new(1)) {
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
    }
    out
}

fn compare(directory: &Path, name: &str, settings: &Settings) {
    let read = |suffix: &str| {
        fs::read_to_string(directory.join(format!("{name}{suffix}"))).expect("reads the case")
    };
    let actual = offered(&read(".txt"), settings);
    let expected = read(".expected.txt");
    if actual == expected {
        return;
    }
    let mut case = "";
    let mut wrong = 0;
    let mut report = String::new();
    // Each case with what follows it, so that one more item moves no other case.
    let mut ours = actual.split_inclusive('\n').peekable();
    for line in expected.split_inclusive('\n') {
        if !line.starts_with('\t') {
            for left in std::iter::from_fn(|| ours.next_if(|line| line.starts_with('\t'))) {
                wrong += 1;
                write!(report, "{case}+{left}").expect("writes to a string");
            }
            case = line;
            assert_eq!(ours.next(), Some(line), "the cases are in order");
            continue;
        }
        let own = ours.next_if(|line| line.starts_with('\t')).unwrap_or("\n");
        if own != line {
            wrong += 1;
            write!(report, "{case}-{line}+{own}").expect("writes to a string");
        }
    }
    panic!("{name}: {wrong} items differ\n{report}");
}

fn cases() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases")
}

/// Compares the cases `name` of `directory`, offered with the settings beside them.
fn check(directory: &Path, name: &str) {
    let read = |suffix: &str| fs::read_to_string(directory.join(format!("{name}{suffix}")));
    let json = read(".json").expect("reads the settings");
    let configuration: Configuration = serde_json::from_str(&json).expect("settings");
    let mut files = Files::default();
    if let Ok(snippets) = read(".snippets/snippets.json") {
        files.add_snippets(&snippets).expect("snippets");
    }
    if let Ok(profiles) = read(".snippets/syntaxProfiles.json") {
        files.add_profiles(&profiles).expect("profiles");
    }
    let settings = configuration.settings(files).expect("Emmet is on");
    compare(directory, name, &settings);
}

#[test]
fn offers_what_emmet_does() {
    for name in ["suggested", "plain", "written", "preferred", "own"] {
        check(&cases(), name);
    }
}

#[test]
fn a_line_that_nests_or_repeats_without_end_gives_no_endless_answer() {
    let settings = Settings::default();
    for line in [
        format!("{}b", "a>".repeat(50_000)),
        format!("{}a>b", "(".repeat(50_000)),
        "x]".repeat(50_000),
        format!("{}i.x", "<a b=c>".repeat(10_000)),
        "a*99999999999999999999>b*999".to_owned(),
        "lorem99999999999999999999".to_owned(),
        "a$@99999999999999999999*3".to_owned(),
    ] {
        for item in complete(&line, line.len(), &settings, &mut Random::new(1)) {
            assert!(item.snippet.len() < 200_000, "{}", item.snippet.len());
        }
    }
}

#[test]
fn a_class_goes_to_each_element_of_a_snippet_once() {
    // Emmet's own answer has `b b` here, as the snippet's elements share one list of names there.
    let settings = Settings::default();
    let items = complete("p+!.a.b", 7, &settings, &mut Random::new(1));
    let elements = items[0].snippet.matches(" class=\"a b\"").count();
    assert_eq!(elements, 2, "{}", items[0].snippet);
}
