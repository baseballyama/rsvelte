use super::*;

fn listed_of(sheet: &str) -> String {
    let text = format!("<style>\n{sheet}\n</style>");
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text).expect("parses");
    let sheet = crate::stylesheet::of(&component, &text)
        .expect("reads as CSS")
        .expect("has a style sheet");
    listed(sheet, &text)
}

/// What `vscode-css-languageservice` 6.3.10 finds and offers for each color.
#[test]
fn finds_and_writes_colors_as_the_language_service() {
    let sheet = " a { color: red; background: #abc; border-color: rgb(1 2 3 / 50%); \
                 x: hsl(120deg, 50%, 25%); y: lab(50% 40 -20); z: oklch(0.5 0.1 200 / .3); \
                 w: hwb(10 20% 30%) } ";
    let expected = [
        [
            "1:12-1:15 1 0 0 1",
            "rgb(255, 0, 0)",
            "#ff0000",
            "hsl(0, 100%, 50%)",
            "hwb(0 0% 0%)",
            "lab(53.23% 80.11 67.22)",
            "lch(53.23% 104.58 40)",
            "oklab(62.793% 0.22489 0.1258)",
            "oklch(62.793% 0.25768 29.223)",
        ],
        [
            "1:29-1:33 0.6666666666666666 0.7333333333333333 0.8 1",
            "rgb(170, 187, 204)",
            "#aabbcc",
            "hsl(210, 25%, 73%)",
            "hwb(210 67% 20%)",
            "lab(75.11% -2.29 -10.54)",
            "lch(75.11% 10.78 257.75)",
            "oklab(78.444% -0.01138 -0.02857)",
            "oklch(78.444% 0.03075 248.29)",
        ],
        [
            "1:49-1:65 0.00392156862745098 0.00784313725490196 0.011764705882352941 0.5",
            "rgba(1, 2, 3, 0.5)",
            "#01020380",
            "hsla(210, 50%, 1%, 0.5)",
            "hwb(210 0% 99% / 0.5)",
            "lab(0.51% -0.12 -0.47 / 0.5)",
            "lch(0.51% 0.49 255.43 / 0.5)",
            "oklab(8.231% -0.00393 -0.00702 / 0.5)",
            "oklch(8.231% 0.00804 240.792 / 0.5)",
        ],
        [
            "1:70-1:91 0.125 0.375 0.125 1",
            "rgb(32, 96, 32)",
            "#206020",
            "hsl(120, 50%, 25%)",
            "hwb(120 13% 63%)",
            "lab(35.41% -34.26 29.79)",
            "lch(35.41% 45.4 139)",
            "oklab(43.18% -0.09308 0.0695)",
            "oklch(43.18% 0.11616 143.254)",
        ],
        [
            "1:96-1:111 0.6627450980392157 0.3607843137254902 0.6039215686274509 1",
            "rgb(169, 92, 154)",
            "#a95c9a",
            "hsl(312, 31%, 51%)",
            "hwb(312 36% 34%)",
            "lab(50% 40.16 -20.21)",
            "lch(50% 44.96 333.29)",
            "oklab(58.525000000000006% 0.11572 -0.05461)",
            "oklch(58.525% 0.12796 334.736)",
        ],
        [
            "1:116-1:139 0 0.4549019607843137 0.47843137254901963 0.3",
            "rgba(0, 116, 122, 0.3)",
            "#00747a4d",
            "hsla(183, 100%, 24%, 0.3)",
            "hwb(183 0% 52% / 0.3)",
            "lab(44.08% -24.85 -11.19 / 0.3)",
            "lch(44.08% 27.26 204.23 / 0.3)",
            "oklab(50.849% -0.08066 -0.03121 / 0.3)",
            "oklch(50.849% 0.08649 201.15 / 0.3)",
        ],
        [
            "1:144-1:159 0.7 0.2833333333333333 0.2 1",
            "rgb(179, 72, 51)",
            "#b34833",
            "hsl(10, 56%, 45%)",
            "hwb(10 20% 30%)",
            "lab(44.84% 41.95 34.31)",
            "lch(44.84% 54.19 39.28)",
            "oklab(54.047% 0.12004 0.07818)",
            "oklch(54.047% 0.14325 33.075)",
        ],
    ];
    let mut joined = String::new();
    for row in expected {
        joined.push_str(&row.join("\t"));
        joined.push('\n');
    }
    assert_eq!(listed_of(sheet), joined);
}

/// `toFixed` rounds a half away from zero, and `Math.round` a half up.
#[test]
fn rounds_as_javascript() {
    assert_eq!(spaces::round(-0.5), 0.0);
    assert_eq!(spaces::round(2.5), 3.0);
    assert_eq!(spaces::round(0.499_999_999_999_999_94), 0.0);
    assert_eq!(javascript(-0.0), "0");
    assert_eq!(javascript(1e-7), "1e-7");
}
