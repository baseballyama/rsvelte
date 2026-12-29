//! A name a namespace exports and declares again, which TypeScript's emit may read from a binding
//! of the body.

use super::task;

#[test]
fn compilation_refuses_a_name_the_emit_reads_from_a_binding_of_the_body() {
    // TypeScript 6.0.3's `transpileModule` writes `M = a` and `typeof a`, a binding of the body.
    for (source, start) in [
        (
            "namespace N { let a = 2; export const { a } = o; M = a; }",
            40,
        ),
        (
            "namespace N { export const [a] = [1]; function a() {} N.got = typeof a; }",
            47,
        ),
    ] {
        let output = task(source, "ts.compile/default");
        assert!(output.files.is_empty(), "{source}");
        let error = &output.diagnostics[0];
        assert_eq!(error.code, "compile_unsupported", "{source}");
        assert_eq!(
            error.message, "not supported yet: a name a namespace exports and declares again",
            "{source}"
        );
        assert_eq!(error.span.start_offset, start, "{source}");
    }
    // It reads the namespace's property where the export comes first, as the lowering does.
    let output = task(
        "namespace N { export const { a } = o; let a = 2; M = a; }",
        "ts.compile/default",
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
}
