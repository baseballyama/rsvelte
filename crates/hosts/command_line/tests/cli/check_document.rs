//! `check_document`: one document's findings, with its text in place of the file on disk.

use crate::typecheck::{Project, text, typecheck_config};

const TSCONFIG: &str = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler",
"strict":true,"skipLibCheck":true,"noEmit":true,"types":[]},"include":["src"]}"#;

const RIGHT: &str = "<script lang=\"ts\">\n\tconst n: number = 1;\n</script>\n{n}\n";
const WRONG: &str = concat!(
    "<script lang=\"ts\">\n\timport { s } from './other';\n",
    "\tconst n: number = s;\n</script>\n{n}\n"
);

fn project(app: &str) -> Project {
    Project::new(&[
        (
            "rsvelte.config.json",
            &typecheck_config(&rsvelte_test_harness::content_mapper()),
        ),
        ("tsconfig.json", TSCONFIG),
        ("src/App.svelte", app),
        (
            "src/other.ts",
            "export const s = 'é';\nexport const t: number = '';\n",
        ),
    ])
}

#[test]
fn check_document_reports_the_text_it_is_given_and_no_other_file() {
    let project = project(RIGHT);
    let directory = project.0.join("");
    let checked = |text: &str| -> serde_json::Value {
        let json = rsvelte_command_line::check_document(&directory, "src/App.svelte", text)
            .expect("checked");
        serde_json::from_str(&json).expect("JSON")
    };
    assert_eq!(checked(RIGHT), serde_json::json!([]));
    assert_eq!(
        checked(WRONG),
        serde_json::json!([{
            "severity": "error",
            "code": "TS2322",
            "message": "Type 'string' is not assignable to type 'number'.",
            "start": { "line": 2, "character": 7 },
            "end": { "line": 2, "character": 8 },
        }])
    );
    std::fs::write(project.0.join("src/App.svelte"), WRONG).expect("component");
    let report = text(&project.rsvelte(&["typecheck"]).stdout);
    assert!(report.contains("(3,8): error TS2322:"), "{report}");
    assert!(report.contains("other.ts(2,14): error TS2322:"), "{report}");
}

#[test]
fn check_document_rejects_a_file_the_project_does_not_select() {
    let project = project(RIGHT);
    std::fs::write(project.0.join("Outside.svelte"), RIGHT).expect("component");
    let error = rsvelte_command_line::check_document(&project.0.join(""), "Outside.svelte", RIGHT)
        .unwrap_err();
    assert_eq!(error, "Outside.svelte: the project does not select it");
}
