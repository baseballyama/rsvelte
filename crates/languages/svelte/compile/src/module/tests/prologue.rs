use super::{Target, compile};

#[test]
fn a_module_keeps_its_prologue_after_the_runtime_import() {
    // svelte 5.62.0 `compileModule` keeps each directive as a statement where the import ends the
    // prologue, and esrap prints a directive bare wherever it stands, as written.
    let compiled = |path, source| compile(path, source, Target::Client);
    let import = "import * as $ from \"svelte/internal/client\";\n";
    assert_eq!(
        compiled(
            "a.svelte.js",
            "\"use strict\";\n\"other\";\nimport { x } from \"y\";\nexport const a = $state(x);\n"
        ),
        format!(
            "{import}\"use strict\";\n\"other\";\nimport {{ x }} from \"y\";\n\
             export const a = $.proxy(x);\n"
        )
    );
    assert_eq!(
        compile("a.svelte.js", "'use strict'\n", Target::Server),
        "import * as $ from \"svelte/internal/server\";\n'use strict';\n"
    );
    // TypeScript's emit puts `"use strict"` first in a script, once.
    assert_eq!(
        compiled("a.svelte.ts", "\"use client\";\nlet a: number = 1;\n"),
        format!("{import}\"use strict\";\n\"use client\";\nlet a = 1;\n")
    );
    assert_eq!(
        compiled("a.svelte.ts", "\"use strict\";\nlet a: number = 1;\n"),
        format!("{import}\"use strict\";\nlet a = 1;\n")
    );
    // A directive prints as written. TypeScript 6.0.3 counts `"use\x20strict"` as its own, which
    // its emit keeps; svelte 5.62.0 keeps the text.
    for (path, source) in [
        ("a.svelte.js", r#""it\'s";"#),
        ("a.svelte.js", "\"a\\u{1F600}b\";"),
        ("a.svelte.js", "\"\\\nx\";"),
        ("a.svelte.ts", r#""use\x20strict";"#),
        ("a.svelte.ts", r"'use\u0020strict';"),
    ] {
        for (target, runtime) in [(Target::Client, "client"), (Target::Server, "server")] {
            assert_eq!(
                compile(path, &format!("{source}\n"), target),
                format!("import * as $ from \"svelte/internal/{runtime}\";\n{source}\n"),
                "{source}"
            );
        }
    }
}

#[test]
fn a_namespace_export_alone_does_not_make_a_module() {
    // TypeScript 6.0.3's emit, which svelte 5.59.1 `compileModule` reads: `export as namespace`
    // is no module syntax, so the script gets the prologue and no `export {}`; an erased
    // `export type` keeps the module one. The enums take the lowering's path.
    let compiled = |source| compile("a.svelte.ts", source, Target::Client);
    let import = "import * as $ from \"svelte/internal/client\";\n";
    assert_eq!(
        compiled("export as namespace N;\nconst a = 1;\n"),
        format!("{import}\"use strict\";\nconst a = 1;\n")
    );
    assert_eq!(
        compiled("export as namespace N;\nexport type T = 1;\nconst a = 1;\n"),
        format!("{import}const a = 1;\nexport {{}};\n")
    );
    let script = compiled("export as namespace N;\nenum E { A }\n");
    assert!(
        script.starts_with(&format!("{import}\"use strict\";\n")),
        "{script}"
    );
    assert!(!script.contains("export {}"), "{script}");
    let module = compiled("export type T = 1;\nenum E { A }\n");
    assert!(!module.contains("use strict"), "{module}");
    assert!(module.ends_with("export {};\n"), "{module}");
}

#[test]
fn a_string_that_opens_a_list_once_the_emit_erased_types_is_a_directive() {
    // TypeScript 6.0.3's emit, then svelte 5.62.0 `compileModule`: acorn reads the emit, where
    // nothing stands before the string any more.
    let import = "import * as $ from \"svelte/internal/client\";\n";
    for (source, expected) in [
        (
            "import type { T } from \"y\";\n\"use client\";\nexport let a: T = 1 as T;\n",
            "\"use client\";\nexport let a = 1;\n",
        ),
        (
            "type T = 1;\n\"x\";\nlet a: T = 1;\n",
            "\"use strict\";\n\"x\";\nlet a = 1;\n",
        ),
        (
            "\"a\";\ntype T = 1;\n\"b\";\nexport const a = 1;\n",
            "\"a\";\n\"b\";\nexport const a = 1;\n",
        ),
        (
            "export function f() {\n\ttype T = 1;\n\t\"x\";\n\treturn 1;\n}\n",
            "export function f() {\n\t\"x\";\n\treturn 1;\n}\n",
        ),
        (
            "export class A {\n\tdeclare x: number;\n\tm() {\n\t\ttype T = 1;\n\t\t\"s\";\n\t}\n\
             }\n",
            "export class A {\n\tm() {\n\t\t\"s\";\n\t}\n}\n",
        ),
        // A string after what the emit keeps, or in parentheses, is none.
        ("enum E { A }\n\"x\";\n", "(\"x\");\n"),
        (
            "type T = 1;\n(\"x\");\nexport const a = 1;\n",
            "(\"x\");\nexport const a = 1;\n",
        ),
    ] {
        let compiled = compile("a.svelte.ts", source, Target::Client);
        assert!(compiled.starts_with(import), "{source:?}: {compiled}");
        assert!(compiled.ends_with(expected), "{source:?}: {compiled}");
    }
}

#[test]
fn a_string_that_opens_a_namespace_once_the_emit_erased_types_is_a_directive() {
    // TypeScript 6.0.3's emit makes the namespace's body a function's, whose prologue svelte
    // 5.62.0 `compileModule` keeps.
    let compiled = compile(
        "a.svelte.ts",
        "namespace N {\n\ttype T = 1;\n\t\"x\";\n\texport const a = 1;\n}\nexport {};\n",
        Target::Client,
    );
    assert!(compiled.contains("\t\"x\";\n"), "{compiled}");
    assert!(!compiled.contains("(\"x\")"), "{compiled}");
}

#[test]
fn a_function_keeps_the_quotes_of_its_directives() {
    // svelte 5.62.0 `compileModule`: esrap prints a directive as written.
    for path in ["a.svelte.js", "a.svelte.ts"] {
        let compiled = compile(
            path,
            "export function f() {\n\t'x';\n\t\"y\";\n\treturn 1;\n}\n",
            Target::Server,
        );
        assert!(
            compiled.ends_with("export function f() {\n\t'x';\n\t\"y\";\n\treturn 1;\n}\n"),
            "{path}: {compiled}"
        );
    }
}
