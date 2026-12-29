# AGENTS.md

rsvelte (experimental) is a native toolchain for Svelte, written in Rust. It reads each file
once and keeps immutable trees and a database of derived facts. Each task (compile, lint, format
or type check) computes only what it needs, one file per thread. Svelte 5 comes first. The old
port (revision `202af6f2aa`, the last before this rewrite replaced `main`) is only a diff oracle
and a performance baseline; do not copy its design.

Porting a Svelte tool means designing its ideal architecture, not translating its code. When a
good Rust crate already does a general job, such as parsing JavaScript, use it instead of
writing our own. Add a dependency only when it saves real work.

## Principles

| #   | Rule                                                                                             |
| --- | ------------------------------------------------------------------------------------------------ |
| P1  | Decide structure by asking the tree. Only the lexer and parser read source bytes.                |
| P2  | One meaning, one implementation. `client`, `server` and `dev` differ by a parameter, not a copy. |
| P3  | Shared trees are immutable. Never print text and parse it again.                                 |
| P4  | One position type: `Span` (UTF-8 bytes, in one document). One integer never has two meanings.    |
| P5  | No `serde_json::Value` inside. Write public JSON directly when printing.                         |
| P6  | Semantic facts live in side tables, not in the trees.                                            |
| P7  | Claims about speed or correctness need measurements.                                             |

The one exception to P3 and P6: `oxc_semantic` writes the IDs of scopes, symbols and references
into cells of the oxc trees, so analyze each tree once.

Non-goals:

- Bundling and minifying
- Svelte 4 and legacy mode (runes mode only; the compiler rejects `runes={false}` as unsupported)
- Svelte 4 → 5 migration
- Text-level svelte2tsx compatibility
- A broad set of general JavaScript lint checks

## Correctness and speed

- `corpus/` holds real Svelte 5 files under permissive licenses only (MIT, Apache-2.0, ISC,
  BSD-3-Clause or Unlicense). Expected output comes from the official tools; never edit it by
  hand. `cargo test` compares every unit with it and records each verdict in the parity ledger
  (`corpus/_registry/parity/`); a verdict that moves fails the test. To accept an intended
  change, run with `UPDATE_EXPECT=1`.
  See [corpus/README.md](corpus/README.md) and
  [crates/language_independent/corpus/README.md](crates/language_independent/corpus/README.md).
- Speed: compare the official tools, the old port and this rewrite. See
  [tools/performance/README.md](tools/performance/README.md).

```sh
F=tools/oracle/oracle.ts   # zsh does not split $F into words, so keep only the path
mise exec -- node $F regen --task svelte.compile                # the official output
cargo test -p rsvelte_command_line --test corpus                # every corpus unit
CORPUS_MOVES=<file> cargo test -p rsvelte_command_line --test corpus   # every verdict that moved
CORPUS_ACTUAL=1 cargo test -p rsvelte_command_line --test corpus       # write corpus actual/
cargo test -p rsvelte_command_line --test corpus_async         # with experimental.async
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
mise run structure
pnpm install && pnpm run check    # the site and tools/: rsvelte format, lint and typecheck, knip, the English prose lint
```

All JavaScript-side code is TypeScript that Node 26 runs directly, in one pnpm workspace:
`apps/cli`, `apps/rsvelte`, `apps/site` and `tools/*`. The two npm packages also ship
plain JavaScript that their users' Node loads (`launcher.js`, `*.cjs`). A tool writes local
output to its own ignored `generated/`.

## Measuring

- Never read a result through `| tail`, `| head`, `2>/dev/null` or `|| echo 0`. Use a file.
- "Nothing found" needs a positive control: add the defect, see the check fail, remove it.
- Name the tree (`git rev-parse HEAD`), the oracle version and the number of units you measured.
  Write `UNMEASURED` when you measured nothing.
- A reproduced behavior is not a cause. Mark guesses as guesses.

## Code and writing

- Write all code, comments, docs, commits and PRs in plain English.
- Comments: one line that says why. Do not describe what the code does, its history or issue
  numbers.
- Declare a module that only lists child modules inline in its parent
  (`pub mod source { pub mod document; }`). A module with code gets its own `x.rs`.
- Put a module's tests in `x/tests.rs` and declare `#[cfg(test)] mod tests;`.
- Define a helper in the narrowest module that uses it, not in a parent that never does.
- No O(n²) in per-node code; borrow instead of clone.
- Check input once, where it enters. Do not hide a computed span or index behind
  `unwrap_or(0)` / `unwrap_or_default()`.
- Docs: say each thing once, keep it short, and prefer a command over a number in prose.

## Working here

- Other agents work here at the same time. Do not revert changes that are not yours; ask.
- No bare `git stash`, because all worktrees share one stash. One logical change per commit.
- Skills: `full-code-review` (review a branch or PR), `pr` (issue or branch to a ready PR) and `docs`
  (write or edit reader-facing text).
