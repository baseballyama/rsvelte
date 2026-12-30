use super::*;

#[cfg(feature = "trace-artifacts")]
#[test]
fn access_trace_distinguishes_computation_from_cache_hits() {
    let mut registry = ArtifactRegistry::default();
    registry.register::<First>();
    let document = Document::new("file", String::new()).expect("valid document");
    let context = DocumentContext::new(&document, &registry);
    context.get::<First>();
    context.get::<First>();
    assert_eq!(context.computed(), ["same"]);
    assert_eq!(
        context.accesses(),
        [
            ArtifactAccess {
                name: "same",
                cached: false
            },
            ArtifactAccess {
                name: "same",
                cached: true
            },
        ]
    );
}

struct First;
impl Artifact for First {
    type Output = ();

    const NAME: &'static str = "same";

    fn compute(_: &DocumentContext<'_>) {}
}

struct Second;
impl Artifact for Second {
    type Output = ();

    const NAME: &'static str = "same";

    fn compute(_: &DocumentContext<'_>) {}
}

#[test]
#[should_panic(expected = "name `same` is registered twice")]
fn distinct_artifacts_cannot_share_a_name() {
    let mut registry = ArtifactRegistry::default();
    registry.register::<First>();
    registry.register::<Second>();
}

struct Answer;
impl Facet for Answer {
    type Output = &'static str;

    const NAME: &'static str = "answer";
}

#[test]
fn a_fallback_answers_for_a_document_no_provider_handles() {
    let mut registry = ArtifactRegistry::default();
    // Two plugins share one fallback.
    registry.provide_fallback::<Answer>("found", |document| document.path != "none", |_| "found");
    registry.provide_fallback::<Answer>("found", |_| true, |_| "again");
    registry.provide::<Answer>("given", |document| document.path == "given", |_| "given");
    let answer = |path: &str| {
        let document = Document::new(path, String::new()).expect("valid document");
        let context = DocumentContext::new(&document, &registry);
        context.facet::<Answer>().copied()
    };
    assert_eq!(answer("given"), Some("given"));
    assert_eq!(answer("other"), Some("found"));
    assert_eq!(answer("none"), None);
}
