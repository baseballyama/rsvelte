//! `rsvelte typecheck` of a project with a file whose name TypeScript does not read as written.

use crate::typecheck_events::check;

/// Outside Windows TypeScript reads a `\` in a file name as a separator, so it finds no file the
/// tsconfig selects under such a name. svelte-check warns of that at the tsconfig and reports the
/// other files' errors; svelte-check 4.7.8 reports these lines.
#[test]
fn typecheck_checks_the_other_files_beside_a_name_with_a_backslash() {
    let component = "<script lang=\"ts\">\n\tconst s: string = 1;\n</script>\n\n{s}\n";
    let module = "export const s: string = 1;\n";
    let cells = [
        ("src/a\\b.ts", module, "src/C.svelte", component),
        ("src/x\\y.svelte", component, "src/m.ts", module),
    ];
    for (named, named_text, other, other_text) in cells {
        let report = check(&[(named, named_text), (other, other_text)]);
        let at = if other.ends_with(".svelte") {
            "2,8"
        } else {
            "1,14"
        };
        let expected = format!(
            "{other}({at}): error TS2322: Type 'number' is not assignable to type 'string'.\n\
             \nFound 1 error in 1 file.\n"
        );
        assert_eq!(report, expected, "{named}");
    }
}
