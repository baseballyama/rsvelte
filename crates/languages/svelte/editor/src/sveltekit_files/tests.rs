use std::path::Path;

use super::*;

/// The oracle's name of the template that writes `file`.
const fn template(file: RouteFile) -> &'static str {
    match file {
        RouteFile::Page => "page",
        RouteFile::PageLoad => "page-load",
        RouteFile::PageServerLoad => "page-server",
        RouteFile::Layout => "layout",
        RouteFile::LayoutLoad => "layout-load",
        RouteFile::LayoutServerLoad => "layout-server",
        RouteFile::Server => "server",
        RouteFile::Error => "error",
    }
}

/// Each text the official extension's templates write, which `oracle vscode-grammar` records,
/// against ours: every file in every kind of project.
#[test]
fn each_file_holds_what_the_official_extension_writes() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../apps/vscode/upstream/sveltekit-files.json");
    let recorded: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(path).expect("recorded")).expect("JSON");
    let mut compared = 0;
    for file in RouteFile::ALL {
        let kinds = recorded[template(file)].as_object().expect("kinds");
        for (kind, text) in kinds {
            let has = |flag: &str| kind.split(',').any(|on| on == flag);
            let language = match (has("withTs"), has("withSatisfies")) {
                (false, _) => Language::JavaScript,
                (true, false) => Language::TypeScript,
                (true, true) => Language::TypeScriptWithSatisfies,
            };
            // Only a page and a layout read the props types, and only the error page the state.
            let newer = if matches!(file, RouteFile::Error) {
                has("withAppState").then_some(APP_STATE)
            } else {
                has("withProps").then_some(PROPS)
            };
            let project = Project {
                language,
                kit: newer.unwrap_or((2, 0)),
            };
            assert_eq!(
                Some(file.text(project)),
                text.as_str(),
                "{file:?} in {kind:?}"
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 8 * 16);
    assert_eq!(recorded.len(), RouteFile::ALL.len());
}

#[test]
fn a_script_file_takes_the_projects_extension() {
    assert_eq!(RouteFile::PageServerLoad.file_name(true), "+page.server.ts");
    assert_eq!(RouteFile::Server.file_name(false), "+server.js");
    assert_eq!(RouteFile::Error.file_name(true), "+error.svelte");
}
