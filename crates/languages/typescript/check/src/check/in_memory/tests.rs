use rsvelte_typescript_api::Position;

use super::*;

fn check(files: &[(&str, &str)]) -> InMemory {
    let mut registry = Registry::new();
    crate::register(&mut registry);
    let documents: Vec<_> = (files.iter())
        .map(|&(path, text)| Document::new(path, text).unwrap())
        .collect();
    InMemory::new(&registry, &documents, &TypeScriptEnv::default(), false).unwrap()
}

fn error(file: Option<&str>, character: u32) -> Diagnostic {
    let at = |character| Some(Position { line: 1, character });
    Diagnostic {
        file_name: file.map(PathBuf::from),
        start_position: at(character),
        end_position: at(character + 1),
        code: 2322,
        category: 1,
        text: "wrong".to_owned(),
        message_chain: Vec::new(),
    }
}

#[test]
fn a_finding_is_in_the_document_and_at_the_offset_the_checker_reports() {
    let files = [
        ("/a.ts", "let a;\n"),
        ("/b.ts", "let b;\n/* \u{1f600} */ x;\n"),
    ];
    let outputs = check(&files).finish(&[error(Some("/b.ts"), 9)]).unwrap();
    assert!(outputs[0].findings.is_empty());
    let [finding] = outputs[1].findings.as_slice() else {
        panic!("one finding");
    };
    assert_eq!(finding.diagnostic.code, "TS2322");
    assert_eq!(finding.diagnostic.span.text(files[1].1), "x");
}

#[test]
fn an_error_outside_the_documents_fails_the_check() {
    let error = check(&[("/a.ts", "")])
        .finish(&[error(None, 0)])
        .unwrap_err();
    assert_eq!(error, "error TS2322: wrong");
}

#[test]
fn an_error_in_a_packages_declarations_is_not_reported() {
    let outputs = check(&[("/a.ts", "")])
        .finish(&[error(Some("/node_modules/a/index.d.ts"), 0)])
        .unwrap();
    assert!(outputs[0].findings.is_empty());
}

#[test]
fn the_tsconfig_names_the_documents() {
    let check = check(&[("/a.ts", "")]);
    let (path, text) = check.files().last().unwrap();
    assert_eq!(path, Path::new(InMemory::TSCONFIG));
    assert!(text.contains("\"/a.ts\""), "{text}");
    // As in a new Svelte project, where an import names a `.svelte.ts` module by its file.
    assert!(text.contains("allowImportingTsExtensions"), "{text}");
}
