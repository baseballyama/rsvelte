# rsvelte's own units

Cases written for this project, not taken from another repository. Each one pins a defect that
was fixed, or a shape no real project in the corpus happens to use. They are units like any
other: the official tools give the expected output, and `cargo test` keeps their verdicts in the
parity ledger. A case the official compiler rejects stays a unit: the rejection is its expected
result.

| Directory               | Source                    | What it holds                                  |
| ----------------------- | ------------------------- | ---------------------------------------------- |
| `rsvelte/pattern/`      | `rsvelte`                 | compiler, formatter and svelte2tsx repros      |
| `rsvelte/format/`       | `rsvelte`                 | verdicts of the formatter no other unit pins   |
| `rsvelte/lint/`         | `rsvelte`                 | lint cases, one directory per rule             |
| `rsvelte/lint-env/`     | `rsvelte`                 | lint cases whose `package.json` varies         |
| `rsvelte/check/`        | `rsvelte`                 | type check projects                            |
| `rsvelte/crates/`       | `rsvelte`                 | files the old port's crate tests read          |
| `rsvelte/lsp/`          | `rsvelte`                 | language server probes                         |
| `rsvelte/errors/`       | `rsvelte`                 | a component for each code no other unit raises |
| `mutants/`              | `rsvelte-mutants`         | broken copies of components svelte compiles    |
| `format-boundary/`      | `rsvelte-format-boundary` | what the formatter's parsers throw on or read  |
| `test262/`              | `test262`                 | test262's language tests, as rune modules      |
| `typescript/`           | `typescript`              | TypeScript conformance tests, as rune modules  |
| `main-tests/core-1/` …  | `rsvelte-tests-core-1` …  | inputs of the compiler's tests                 |
| `main-tests/formatter/` | `rsvelte-tests-formatter` | inputs of the formatter's tests                |
| `main-tests/other/`     | `rsvelte-tests`           | inputs of the other crates' tests              |
| `held/`                 | none                      | inputs that wait for a fix                     |

`rsvelte/` came from the files of `main` at 41abfd8a6c; `issues/<file>.md` beside a repro says
why it exists. `main-tests/` holds every component and module the tests of `main` at the same
commit passed to the compiler, the formatter, the linter or svelte2tsx, one directory per test.
The type checker sees each source as one project, so `main-tests/` is split into sources small
enough for svelte-check.

`rsvelte/errors/` holds a component for each error or warning code no other unit raises, named
after the code. The codes `uncovered-codes.txt` still lists need a compile option, legacy mode,
experimental async, a custom renderer or a file that is not a component, or svelte never raises
them. `mutants/` is the output of
`node tools/oracle/mutate.ts`: it breaks one node of each component of the MIT sources, and keeps
a copy that svelte rejects. It keeps two for each mutation, code and kind of node, under
`<source>/<mutation>/<code>/`.

`format-boundary/` is the output of `node tools/oracle/format-boundary.ts <test262 checkout>`.
prettier-plugin-svelte reads each part of a component with another parser: Babel or
typescript-estree for a script, Svelte's acorn for the template. When the parser throws, the
plugin keeps the part as written or fails. Real projects almost never hold such code, so the
formatter's rules for it went unmeasured. Each cell puts one payload in one place: a character in
a context (a string, a comment, JSX, between two tokens), a named shape, or a test262 test that must
fail to parse. The places are a script, a module script, a TypeScript script, a script nested in
markup, the template, and a JSON script. `sources.json` names `svelte.format` as the only task
of the source. A new shape the formatter gets wrong goes in `SHAPES` or `CONTEXTS`, not in a
crate test.

`test262/` and `typescript/` are the output of `node tools/oracle/conformance.ts <suite>
<checkout>`, which takes up to eight tests of each directory of test262's `test/language` and of
TypeScript's conformance tests, renamed to `.svelte.js` or `.svelte.ts`. It leaves out a test262
test that must fail to parse or runs only in sloppy mode, as a module is strict, and a TypeScript
test of several files or one TypeScript does not emit alone. The commits it reads are constants of
the tool.

`held/` keeps inputs that no source reads yet, by why: rsvelte panics on them (`panic/`), prints
a projection that is not TypeScript (`invalid-projection/`) or overflows its stack
(`stack-overflow/`), or the official svelte-check overflows its stack (`official-stack-overflow/`).
The corpus test records a panic as `panicked`, but the performance ratchet stops at one, and a
stack overflow ends either run. So the input waits here, and `held.rs` in the command line's
tests fails once one in `panic/` no longer panics. Then move it back to the source its directory
names.

In `check/`, only components and rune modules are units; the corpus does not read the
`tsconfig.json`, `svelte.config.js` and `.ts` files beside them.

## Adding a case

Put the file in the directory under `rsvelte/` of the tool whose bug it pins, then:

```sh
F=tools/oracle/oracle.ts
mise exec -- node $F import --source rsvelte
mise exec -- node $F regen --source rsvelte --path 'svelte/rsvelte/pattern/<file>'
UPDATE_EXPECT=1 cargo test -p rsvelte_command_line --test corpus
```

`--path` takes a unit key (`<family>/<source>/<path>`, as the ledgers print it) or a glob over
unit keys, and may be repeated. Regen runs the units it selects and leaves every other entry of
the packs untouched. The type check still reads the whole source, because it checks a source as
one project.

A file with the same content as a unit of another source is dropped as a duplicate.
