use rsvelte_kernel::source::positions::{LineBreaks, LineIndex};

use super::folding::folding_ranges;
use super::of;
use super::symbols::symbols;

/// The symbols and the folding ranges of `text`'s style sheet, a line each.
fn written(text: &str) -> (Vec<String>, Vec<String>) {
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let sheet = of(&component, text)
        .expect("reads as CSS")
        .expect("has a style sheet");
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let at = |byte: u32| {
        let at = lines.line_column(byte);
        format!("{}:{}", at.line - 1, at.column)
    };
    let symbols = (symbols(sheet, text).iter())
        .map(|s| {
            format!(
                "{}-{} {}",
                at(s.span.start_offset),
                at(s.span.end_offset),
                s.name
            )
        })
        .collect();
    let folding = (folding_ranges(sheet, text).iter())
        .map(|range| {
            let kind = range
                .kind
                .map_or_else(String::new, |kind| format!(" {}", kind.name()));
            format!("{}-{}{kind}", range.start_line, range.end_line)
        })
        .collect();
    (symbols, folding)
}

/// Style sheets, with the symbols and the folding ranges svelte-language-server 0.18.6 gives them.
const CASES: [(&str, &[&str], &[&str]); 3] = [
    (
        r#"<div class="a">x</div>
<style>
  /* a
     comment */
  .a, div > p:hover {
    color: red;
  }
  @media (max-width: 600px) {
    .a { color: blue; }
    .b {
      color: green;
    }
  }
  @keyframes spin {
    from { transform: rotate(0) }
    to { transform: rotate(1turn) }
  }
  :global(.x) .y { &.z { color: red } }
</style>
"#,
        &[
            "4:2-6:3 .a",
            "4:6-6:3 div > p:hover",
            "7:2-12:3 @media (max-width: 600px)",
            "8:4-8:23 .a",
            "9:4-11:5 .b",
            "13:2-16:3 @keyframes spin",
            "17:2-17:39 :global(.x) .y",
            "17:19-17:37 &.z",
        ],
        &["2-3 comment", "4-5", "7-11", "9-10", "13-15"],
    ),
    (
        "<style>
	/* #region colors */
	.a {
		color: red; }
	/* #endregion */
	@font-face {
		font-family: x;
	}
	@supports (display: grid) {
		.g {
			display: grid;
		}
	}
	.p {
		.q {
			color: red;
		}
		/* last */
	}
	@keyframes -webkit-x {
		0% {
			opacity: 0;
		}
	}
</style>
",
        &[
            "2:1-3:15 .a",
            "5:1-7:2 @font-face",
            "9:2-11:3 .g",
            "13:1-18:2 .p",
            "14:2-16:3 .q",
            "19:1-23:2 @keyframes -webkit-x",
        ],
        &[
            "1-4 region",
            "2-3",
            "5-6",
            "8-11",
            "9-10",
            "13-17",
            "14-15",
            "19-22",
            "20-21",
        ],
    ),
    (
        "<style>
	@media /* m */ screen {
		.a { color: red }
	}
	.n {
		@keyframes k {
			from { opacity: 0 }
		}
		@media print {
			color: red;
		}
	}
</style>
",
        &[
            "1:1-3:2 @media screen",
            "2:2-2:19 .a",
            "4:1-11:2 .n",
            "8:2-10:3 @media print",
        ],
        &["1-2", "4-10", "5-6", "8-9"],
    ),
];

#[test]
fn lists_and_folds_as_the_official_server() {
    for (text, expected_symbols, expected_folding) in CASES {
        let (symbols, folding) = written(text);
        assert_eq!(symbols, expected_symbols, "{text}");
        assert_eq!(folding, expected_folding, "{text}");
    }
}

#[test]
fn reads_no_other_language() {
    let read = |text: &str| {
        let component = rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text)
            .expect("parses");
        of(&component, text).map(|sheet| sheet.is_some())
    };
    read("<style lang=\"scss\">a { b { c: d } }</style>").expect_err("reads no SCSS");
    assert!(read("<style type=\"text/css\">a {}</style>").is_ok_and(|some| some));
    assert!(read("<p>a</p>").is_ok_and(|some| !some));
}
