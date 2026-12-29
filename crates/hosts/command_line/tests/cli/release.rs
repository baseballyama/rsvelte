//! `rsvelte`, the command people install: its commands, and what it refuses.

use std::process::Output;

use crate::Scratch;
struct Project(Scratch);

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        Self(Scratch::new(files))
    }

    fn rsvelte(&self, arguments: &[&str]) -> Output {
        crate::rsvelte(&self.0)
            .args(arguments)
            .output()
            .expect("run CLI")
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn help_and_version_succeed_and_a_development_command_is_unknown() {
    let project = Project::new(&[]);
    let help = project.rsvelte(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let help = text(&help.stdout);
    for command in ["lint", "format", "typecheck"] {
        assert!(help.contains(command), "{help}");
    }
    let version = project.rsvelte(&["--version"]);
    assert_eq!(
        text(&version.stdout).trim(),
        concat!("rsvelte ", env!("CARGO_PKG_VERSION"))
    );
    for arguments in [
        &["corpus", "."][..],
        &["check"],
        &["--config", "x", "lint"],
        &[],
    ] {
        let output = project.rsvelte(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
    }
}

/// `--fail-on-warnings` is `typecheck`'s, alone or among other commands.
#[test]
fn fail_on_warnings_without_typecheck_is_refused() {
    let project = Project::new(&[]);
    for arguments in [
        &["version", "--fail-on-warnings"][..],
        &["format", "lint", "--fail-on-warnings"],
    ] {
        let output = project.rsvelte(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        let stderr = text(&output.stderr);
        assert!(
            stderr.contains("--fail-on-warnings applies to `typecheck`"),
            "{arguments:?}: {stderr}"
        );
    }
}

#[test]
fn help_prints_the_guide_to_the_command_it_names() {
    let project = Project::new(&[]);
    let overview = text(&project.rsvelte(&["help"]).stdout);
    assert_eq!(overview, text(&project.rsvelte(&["--help"]).stdout));
    for command in ["typecheck", "version"] {
        let usage = format!("Usage: rsvelte {command} ");
        for arguments in [
            &["help", command][..],
            &[command, "--help"],
            &["-h", command],
            &[command, "--bogus", "-V", "-h", "--config"],
        ] {
            let output = project.rsvelte(arguments);
            assert_eq!(output.status.code(), Some(0), "{arguments:?}");
            assert!(output.stderr.is_empty(), "{arguments:?}");
            let guide = text(&output.stdout);
            assert!(guide.starts_with(&usage), "{arguments:?}: {guide}");
        }
    }
    // `format` and `lint` take oxfmt's and oxlint's arguments, so their guides are their help.
    for command in ["format", "lint"] {
        let own = text(&project.rsvelte(&[command, "--help"]).stdout);
        assert!(own.contains(&format!("rsvelte {command}")), "{own}");
        for arguments in [&["help", command][..], &["-h", command]] {
            let output = project.rsvelte(arguments);
            assert_eq!(output.status.code(), Some(0), "{arguments:?}");
            assert_eq!(text(&output.stdout), own, "{arguments:?}");
        }
    }
    for arguments in [&["help", "help"][..], &["help", "--help"]] {
        let guide = text(&project.rsvelte(arguments).stdout);
        assert!(
            guide.starts_with("Usage: rsvelte help "),
            "{arguments:?}: {guide}"
        );
    }
    let unknown = project.rsvelte(&["help", "check"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(text(&unknown.stderr).contains("unknown command `check`"));
    let extra = project.rsvelte(&["help", "typecheck", "src"]);
    assert_eq!(extra.status.code(), Some(2));
    let guide = text(
        &project
            .rsvelte(&["help", "typecheck", "-V", "--bogus"])
            .stdout,
    );
    assert!(guide.starts_with("Usage: rsvelte typecheck "), "{guide}");
    // An option's value is not a request for help.
    let typecheck = project.rsvelte(&["typecheck", "--config-runtime-arg", "-h"]);
    assert!(!text(&typecheck.stdout).contains("Usage:"));
}

#[test]
fn lint_is_oxlint_with_svelte_files_linted_natively() {
    let project = Project::new(&[
        ("a.ts", "const unused = 1\n"),
        (
            "B.svelte",
            "<script>\n\tlet unused = 1;\n</script>\n<button>x</button>\n",
        ),
    ]);
    // As oxlint, a run with warnings only succeeds unless warnings are denied.
    let lint = project.rsvelte(&["lint", "-f", "unix"]);
    let report = text(&lint.stdout);
    assert_eq!(lint.status.code(), Some(0), "{report}");
    assert!(report.contains("a.ts:1:7:"), "{report}");
    // The Svelte linter's no-unused-vars, which reads the template, and not oxlint's.
    assert!(
        report.contains("B.svelte:2:6: 'unused' is assigned a value but never used."),
        "{report}"
    );
    assert_eq!(report.matches("B.svelte").count(), 1, "{report}");
    let denied = project.rsvelte(&["lint", "--deny-warnings"]);
    assert_eq!(denied.status.code(), Some(1));
    // A Svelte rule is configured as oxlint configures its own.
    std::fs::write(
        project.0.join(".oxlintrc.json"),
        r#"{ "rules": { "svelte/button-has-type": "error", "no-unused-vars": "off" } }"#,
    )
    .unwrap();
    let configured = project.rsvelte(&["lint", "-f", "unix"]);
    let report = text(&configured.stdout);
    assert_eq!(configured.status.code(), Some(1), "{report}");
    assert!(
        report.contains("B.svelte:4:1:") && report.contains("svelte(button-has-type)"),
        "{report}"
    );
    assert!(!report.contains("unused"), "{report}");
}

#[test]
fn lint_applies_directive_comments_to_svelte_findings_as_oxlint_does() {
    let project = Project::new(&[
        (
            ".oxlintrc.json",
            r#"{ "rules": { "svelte/no-at-html-tags": "error", "no-unused-vars": "error" } }"#,
        ),
        (
            "A.svelte",
            concat!(
                "<script>\n",
                "\t// eslint-disable-next-line no-unused-vars\n",
                "\tlet a = 1;\n",
                "\t// oxlint-disable-next-line\n",
                "\tlet b = 1;\n",
                "\t// oxlint-disable-next-line svelte/no-at-html-tags\n",
                "\tlet html = '';\n",
                "</script>\n",
                "<!-- oxlint-disable-next-line svelte/no-at-html-tags -->\n",
                "{@html html}\n",
                "<!-- eslint-disable-next-line -->\n",
                "<p></p>\n",
            ),
        ),
    ]);
    let lint = project.rsvelte(&["lint", "-f", "unix"]);
    let report = text(&lint.stdout);
    assert_eq!(lint.status.code(), Some(0), "{report}");
    assert!(!report.contains("A.svelte"), "{report}");
    // Each directive that turns nothing off is reported once: oxlint the script's, the Svelte
    // linter the template's.
    let unused = project.rsvelte(&["lint", "-f", "unix", "--report-unused-disable-directives"]);
    let report = text(&unused.stdout);
    let lines: Vec<&str> = report
        .lines()
        .filter(|line| line.starts_with("A.svelte"))
        .collect();
    assert_eq!(lines.len(), 2, "{report}");
    assert!(lines[0].starts_with("A.svelte:6:2: Unused"), "{report}");
    assert!(
        lines[1].starts_with("A.svelte:11:1: Unused eslint-disable-next-line directive"),
        "{report}"
    );
}

#[test]
fn lint_reads_a_typescript_configuration_with_node() {
    let project = Project::new(&[
        (
            "oxlint.config.ts",
            concat!(
                "const level: string = 'error';\n",
                "export default { rules: { 'svelte/no-at-html-tags': level } };\n",
            ),
        ),
        (
            "A.svelte",
            "<script>\n\tlet html = '';\n</script>\n{@html html}\n",
        ),
    ]);
    let lint = project.rsvelte(&["lint", "-f", "unix"]);
    let report = format!("{}{}", text(&lint.stdout), text(&lint.stderr));
    assert_eq!(lint.status.code(), Some(1), "{report}");
    assert!(report.contains("A.svelte:4:1:"), "{report}");
}

#[test]
fn lint_reads_vite_config_only_where_vite_plus_runs_it() {
    let [manifest, loader] = crate::VITE_PLUS;
    let project = Project::new(&[
        manifest,
        loader,
        (
            "vite.config.ts",
            "export default { fmt: {}, lint: { rules: { 'svelte/no-at-html-tags': 'error' } } };\n",
        ),
        (
            "A.svelte",
            "<script>\n\tlet html = '';\n</script>\n{@html html}\n",
        ),
    ]);
    let lint = |vite_plus: bool| {
        let mut command = crate::rsvelte(&project.0);
        command.args(["lint", "-f", "unix"]);
        if vite_plus {
            command.env("VP_VERSION", "1.0.0");
        }
        let lint = command.output().expect("run CLI");
        let report = format!("{}{}", text(&lint.stdout), text(&lint.stderr));
        (lint.status.code(), report)
    };
    let (code, report) = lint(true);
    assert_eq!(code, Some(1), "{report}");
    assert!(report.contains("A.svelte:4:1:"), "{report}");
    let (code, report) = lint(false);
    assert_eq!(code, Some(0), "{report}");
}

#[test]
fn lint_checks_the_svelte_configuration_once() {
    let project = Project::new(&[
        (
            ".oxlintrc.json",
            r#"{ "settings": { "svelte": { "typo": 1 } } }"#,
        ),
        ("A.svelte", "<p></p>\n"),
        ("B.svelte", "<p></p>\n"),
    ]);
    let lint = project.rsvelte(&["lint"]);
    let (stdout, stderr) = (text(&lint.stdout), text(&lint.stderr));
    assert_eq!(lint.status.code(), Some(1), "{stdout}{stderr}");
    let output = format!("{stdout}{stderr}");
    assert_eq!(
        output
            .matches("settings.svelte: unknown field `typo`")
            .count(),
        1,
        "{output}"
    );
    std::fs::write(
        project.0.join(".oxlintrc.json"),
        r#"{ "rules": { "svelte/no-at-html-tags": ["error", { "x": 1 }] } }"#,
    )
    .unwrap();
    let lint = project.rsvelte(&["lint"]);
    let output = format!("{}{}", text(&lint.stdout), text(&lint.stderr));
    assert_eq!(lint.status.code(), Some(1), "{output}");
    assert_eq!(output.matches("takes no options").count(), 1, "{output}");
}

/// The Svelte linter reads the type a module the component imports declares.
#[test]
fn lint_reads_the_types_an_imported_module_declares() {
    let component = |name: &str| {
        format!(
            "<script lang=\"ts\">\n\timport {{ {name} }} from '$lib/paths';\n</script>\n\n\
             <a href={{{name}()}}>x</a>\n"
        )
    };
    let project = Project::new(&[
        (
            ".oxlintrc.json",
            r#"{ "rules": { "svelte/no-navigation-without-resolve": "error" } }"#,
        ),
        (
            "package.json",
            r#"{"devDependencies":{"@sveltejs/kit":"^2.0.0"}}"#,
        ),
        (
            "tsconfig.json",
            concat!(
                r#"{"compilerOptions":{"paths":{"$lib/*":["./src/lib/*"]}},"#,
                r#""include":["src/**/*.ts","src/**/*.svelte"]}"#,
            ),
        ),
        (
            "src/lib/paths.ts",
            concat!(
                "import type { ResolvedPathname } from '$app/types';\n",
                "export declare function home(): ResolvedPathname;\n",
                "export declare function plain(): string;\n",
            ),
        ),
        ("src/routes/A.svelte", &component("home")),
        ("src/routes/B.svelte", &component("plain")),
    ]);
    let lint = project.rsvelte(&["lint", "-f", "unix", "src"]);
    let report = text(&lint.stdout);
    assert_eq!(lint.status.code(), Some(1), "{report}");
    assert!(!report.contains("A.svelte"), "{report}");
    assert!(report.contains("B.svelte:5:4:"), "{report}");
}

#[test]
fn lint_gives_a_built_in_rule_its_options_in_a_component() {
    let project = Project::new(&[
        (
            ".oxlintrc.json",
            r#"{ "rules": {
                "no-unused-vars": ["error", { "varsIgnorePattern": "^_" }],
                "no-undef": ["error", { "typeof": true }]
            } }"#,
        ),
        (
            "App.svelte",
            "<script lang=\"ts\">\n\tconst _unused = 1;\n\tconst b = 2;\
             \n\tif (typeof missing === 'undefined') {}\n</script>\n",
        ),
    ]);
    let lint = project.rsvelte(&["lint", "App.svelte"]);
    let output = format!("{}{}", text(&lint.stdout), text(&lint.stderr));
    assert_eq!(lint.status.code(), Some(1), "{output}");
    assert!(!output.contains("'_unused'"), "{output}");
    assert!(
        output.contains(
            "'b' is assigned a value but never used. Allowed unused vars must match /^_/u."
        ),
        "{output}"
    );
    assert!(output.contains("'missing' is not defined."), "{output}");
    // An option oxlint takes and the Svelte linter does not fails when the configuration is read.
    std::fs::write(
        project.0.join(".oxlintrc.json"),
        r#"{ "rules": { "no-unused-vars": ["error", { "typo": 1 }] } }"#,
    )
    .unwrap();
    let lint = project.rsvelte(&["lint", "App.svelte"]);
    let output = format!("{}{}", text(&lint.stdout), text(&lint.stderr));
    assert_eq!(lint.status.code(), Some(1), "{output}");
    assert_eq!(
        output.matches("unknown field `typo`").count(),
        1,
        "{output}"
    );
}

#[test]
fn version_names_the_oracles_of_the_corpus_and_the_type_checker() {
    #[derive(serde::Deserialize)]
    struct Task {
        oracles: std::collections::BTreeMap<String, String>,
    }
    let oracles = include_str!("../../../../../corpus/_registry/oracles.json");
    let tasks: std::collections::BTreeMap<String, Task> = serde_json::from_str(oracles).unwrap();
    let config =
        crate::typecheck::typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let project = Project::new(&[("rsvelte.config.json", &config)]);
    let output = project.rsvelte(&["version"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let report = text(&output.stdout);
    assert!(
        report.starts_with(concat!("rsvelte ", env!("CARGO_PKG_VERSION"), " (")),
        "{report}"
    );
    for (task, covers) in [
        ("svelte.lint", "lint of Svelte files"),
        ("svelte.format", "format of Svelte files"),
        ("svelte.check", "typecheck of Svelte files"),
    ] {
        let section = report
            .split(&format!("\n  {covers}:\n"))
            .nth(1)
            .unwrap_or_else(|| panic!("no {covers}: {report}"));
        for (name, version) in &tasks[task].oracles {
            assert!(
                section.contains(&format!("    {name} {version}\n")),
                "{name}: {report}"
            );
        }
    }
    for built_on in ["oxfmt", "oxc"] {
        let line = format!("\n  {built_on} ");
        let version = report
            .split(&line)
            .nth(1)
            .and_then(|rest| rest.chars().next());
        assert!(
            version.is_some_and(|c| c.is_ascii_digit()),
            "{built_on}: {report}"
        );
    }
    let checker = report
        .split("\nType checker that typecheck runs here:\n  ")
        .nth(1)
        .unwrap_or_else(|| panic!("{report}"));
    let (program, _) = rsvelte_test_harness::NodePackages::locate().type_checker();
    assert!(checker.starts_with(&*program.to_string_lossy()), "{report}");
    let without = Project::new(&[]);
    let report = text(&without.rsvelte(&["version"]).stdout);
    assert!(report.contains("runs here:\n  none: "), "{report}");
    assert_eq!(without.rsvelte(&["version", "x"]).status.code(), Some(2));
    let broken = without.rsvelte(&["version", "--config", "missing.json"]);
    assert_eq!(broken.status.code(), Some(2));
    assert_eq!(text(&broken.stdout), "");
}

#[test]
fn lint_reads_the_scripts_of_a_component_as_svelte_does() {
    let project = Project::new(&[
        (
            ".oxlintrc.json",
            r#"{ "rules": { "no-debugger": "error" } }"#,
        ),
        (
            "Attribute.svelte",
            "<p title=\"<script>debugger;</script>\">x</p>\n",
        ),
        ("Html.svelte", "{@html \"<script>debugger;</script>\"}\n"),
        (
            "Head.svelte",
            "<svelte:head><script>debugger;</script></svelte:head>\n",
        ),
        (
            "Both.svelte",
            concat!(
                "<script module>\n\tdebugger;\n</script>\n",
                "<script lang=\"ts\">\n\tdebugger;\n</script>\n",
            ),
        ),
    ]);
    let lint = project.rsvelte(&["lint", "-f", "unix"]);
    let report = text(&lint.stdout);
    // Each of these is text to Svelte, not a script.
    for file in ["Attribute.svelte", "Html.svelte", "Head.svelte"] {
        assert!(!report.contains(file), "{file}: {report}");
    }
    for position in ["Both.svelte:2:2:", "Both.svelte:5:2:"] {
        assert!(report.contains(position), "{position}: {report}");
    }
}

/// The child that frees a run's memory sometimes first runs after the run has exited; it must
/// still end instead of keeping the memory. Without that, about 1 run in 400 left a child on a
/// 16-core Linux machine, so this many runs miss it about once in 2,500 times.
#[cfg(target_os = "linux")]
#[test]
fn the_child_that_frees_a_runs_memory_ends_when_it_runs_late() {
    let program = rsvelte_kernel::source::paths::canonicalize(env!("CARGO_BIN_EXE_rsvelte"))
        .expect("the program");
    for _ in 0..3_000 {
        let status = std::process::Command::new(&program)
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .status()
            .expect("run the program");
        assert!(status.success());
    }
    // A child of a run of another test may be between its parent's death and its own.
    let left = || -> std::collections::BTreeSet<u32> {
        let mut left = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir("/proc").expect("/proc") {
            let path = entry.expect("an entry of /proc").path();
            let Some(pid) = path.file_name().and_then(|n| n.to_str()?.parse().ok()) else {
                continue;
            };
            let Ok(stat) = std::fs::read_to_string(path.join("stat")) else {
                continue;
            };
            let parent = stat
                .rsplit(')')
                .next()
                .and_then(|s| s.split_whitespace().nth(1));
            let mine = parent.is_some_and(|p| p == std::process::id().to_string());
            if !mine && std::fs::read_link(path.join("exe")).is_ok_and(|exe| exe == program) {
                left.insert(pid);
            }
        }
        left
    };
    let first = left();
    std::thread::sleep(std::time::Duration::from_secs(1));
    let stayed: Vec<u32> = left().intersection(&first).copied().collect();
    assert_eq!(
        stayed,
        Vec::<u32>::new(),
        "processes of {program:?} that outlived their runs"
    );
}
