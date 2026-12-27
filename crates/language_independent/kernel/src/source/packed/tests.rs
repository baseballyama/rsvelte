use super::{Run, Strings, Text};

static STRINGS: Strings = Strings::new(concat!("alpha", "beta", "gamma", "é"));
static SORTED: &[Text] = &[
    Text::new(0, 5),
    Text::new(5, 4),
    Text::new(9, 5),
    Text::new(14, 2),
];

#[test]
fn a_text_is_its_bytes_of_the_strings() {
    assert_eq!(STRINGS.get(SORTED[1]), "beta");
    assert_eq!(STRINGS.get(SORTED[3]), "é");
    assert_eq!(
        STRINGS.iter(SORTED).collect::<Vec<_>>(),
        ["alpha", "beta", "gamma", "é"]
    );
}

#[test]
fn contains_and_search_compare_whole_texts() {
    assert!(STRINGS.contains(SORTED, "gamma"));
    assert!(!STRINGS.contains(SORTED, "gam"));
    assert_eq!(STRINGS.search(SORTED, "beta", |&text| text), Ok(1));
    assert_eq!(STRINGS.search(SORTED, "é", |&text| text), Ok(3));
    assert_eq!(STRINGS.search(SORTED, "c", |&text| text), Err(2));
}

#[test]
fn a_comparison_ignoring_case_still_compares_whole_texts() {
    assert!(STRINGS.is_ignoring_ascii_case(SORTED[1], "BETA"));
    assert!(!STRINGS.is_ignoring_ascii_case(SORTED[1], "BET"));
    assert!(!STRINGS.is_ignoring_ascii_case(SORTED[1], "BETAS"));
}

#[test]
fn a_run_is_its_rows_of_the_table() {
    assert_eq!(Run::new(1, 2).of(SORTED), &SORTED[1..3]);
    assert_eq!(Run::EMPTY.of(SORTED), []);
    assert!(Run::EMPTY.is_empty());
}
