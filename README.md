# rsvelte (experimental)

A native toolchain for Svelte 5, written in Rust: compile, lint, format and type check. It reads each
file once and keeps immutable trees and a database of facts derived from them. A task computes
only what it needs, one file per thread.

## Speed

| Task         | Compared with                              | Their time | rsvelte |    Speed | Peak memory, theirs → rsvelte |
| ------------ | ------------------------------------------ | ---------: | ------: | -------: | ----------------------------: |
| Lint         | ESLint, 1 thread (its default)             |    22.81 s | 0.059 s | **390×** |                652 MB → 26 MB |
|              | ESLint, `--concurrency=auto`               |     7.05 s | 0.059 s | **120×** |               4.34 GB → 26 MB |
| Format check | prettier                                   |    11.53 s | 0.015 s | **770×** |                319 MB → 13 MB |
|              | oxfmt                                      |    0.061 s | 0.015 s | **4.1×** |                145 MB → 13 MB |
|              | tidy                                       |    0.021 s | 0.015 s | **1.4×** |                 17 MB → 13 MB |
| Type check   | svelte-check, both on TypeScript 7         |     8.67 s |  2.60 s | **3.3×** |             1.17 GB → 1.08 GB |
|              | svelte-check, both on `tsrs`               |     7.91 s |  1.84 s | **4.3×** |               880 MB → 767 MB |
| Compile      | svelte/compiler on 1 thread, rsvelte on 16 |     5.29 s | 0.056 s |  **94×** |               280 MB → 354 MB |
| Vite build   | svelte/compiler                            |     4.99 s |  1.84 s | **2.7×** |              1.21 GB → 587 MB |

The conditions, in December 2026:

- **Machine:** a c7g.4xlarge of Amazon Web Services (AWS) with 16 Arm cores, Ubuntu 24.04 and Node 26.15.1. Nothing else ran beside a command.
- **Numbers:** each is the median of five runs. The memory is the peak of all the processes that a command starts.
- **Projects:** the type check reads `flowbite-svelte`, with 1,296 components. The others read `shadcn-svelte`: 1,681 components for the lint and the
  format, 1,678 for the compile and 697 for the build.
- **Versions:** rsvelte 0.14.1 for the compile and the build, and 0.14.0 for the others. The linter is ESLint 10.17.0.
  The formatters are prettier 3.10.3, oxfmt 0.84.0 and tidy 2.2.4. The type check uses svelte-check 4.8.2, TypeScript 7.1.2 and tsrs 7.1.0.
  The compile and the build use Svelte 5.63.0 and Vite 8.1.5.
- **Same work:** both linters run the same 33 rules, the formatters have the same options, and both compilers run in runes mode.
- **Format:** the first `rsvelte` after an install starts through Node and takes 47 ms. `time` counts in milliseconds, so 770× is approximate.
- **Compile:** the time is that of the compile alone, without the start of Node and the reading of files.
  JavaScript runs on one thread, so `svelte/compiler` does too. rsvelte uses all 16 cores, through 16 workers of Node.
  On one thread, as Vite calls it, rsvelte takes 0.553 s and 36 MB, and is 9.6 times as fast.
- **Type check and build:** both sides also run the type checker or Vite itself, and the times include that.

### Videos

Each video plays one of the five runs of a command in real time, so its numbers can differ a little from the table.

![ESLint on one thread, ESLint with `--concurrency=auto` and `rsvelte lint`, with the same rules on a large open-source Svelte project: 22.8 s, 7.0 s and 0.06 s](.github/assets/lint.gif)

All three lint [`shadcn-svelte`](https://github.com/huntabyte/shadcn-svelte). ESLint uses one thread by default.

<details>
<summary>Format check: 11.53 s with prettier, 15 ms with rsvelte</summary>

![Format check of 1,681 components with the same options: `prettier` 11.56 s; `oxfmt` 62 ms; `tidy` 21 ms; `rsvelte format` 15 ms](.github/assets/format.gif)

All four check the Svelte files of `shadcn-svelte`. This is a later run of `rsvelte`, which starts the program itself.

</details>

<details>
<summary>Type check: 7.9 s with svelte-check, 1.8 s with rsvelte, both on tsrs</summary>

![Type check with `svelte-check` and `rsvelte typecheck`, first both on TypeScript 7, then both on `tsrs`: 8.7 s and 2.6 s, then 7.9 s and 1.8 s](.github/assets/typecheck.gif)

All four type check [`flowbite-svelte`](https://github.com/themesberg/flowbite-svelte). The time of `svelte-check` includes about 0.6 s
to generate SvelteKit's types, which `rsvelte typecheck` reads as they are.

</details>

<details>
<summary>Compile: 5.29 s with svelte/compiler on 1 thread, 56 ms with rsvelte on 16 threads</summary>

![Compile 1,678 components: `svelte/compiler` on 1 thread, 5.29 s; `@rsvelte/rsvelte/compiler` on 16 threads, 56 ms](.github/assets/compile.gif)

One script calls the `compile` of each package for every component of `shadcn-svelte`, once for the browser and once for the server.

</details>

<details>
<summary>Vite build: 4.99 s with svelte/compiler, 1.84 s with rsvelte</summary>

![Build with Vite, first with `svelte/compiler`, then with `@rsvelte/rsvelte/compiler`: 4.99 s and 1.84 s](.github/assets/build.gif)

Vite builds an app of 697 components of `shadcn-svelte`: those that need neither SvelteKit nor a package in legacy mode.

</details>

## Use

```sh
npx @rsvelte/cli lint
npx @rsvelte/cli format --check
npx @rsvelte/cli typecheck   # needs a type checker: npm install --save-dev tsrs
```

| To                                                               | Use                                                                                              |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Lint, format and type check in a terminal                        | [`@rsvelte/cli`](apps/cli/README.md)                                                             |
| Compile in Vite, SvelteKit or a browser (WebAssembly)            | [`@rsvelte/rsvelte`](apps/rsvelte/README.md), which also has each tool as a JavaScript function  |
| See problems and get TypeScript's features in Visual Studio Code | [The extension](apps/vscode/README.md); other editors can run its language server, `rsvelte lsp` |
| Run ESLint after `rsvelte lint` without duplicates               | [`@rsvelte/eslint-plugin`](apps/rsvelte/eslint-plugin/README.md)                                 |

The [site's guide](https://baseballyama.github.io/rsvelte/guide) explains each one, and the
[playground](https://baseballyama.github.io/rsvelte/playground) runs rsvelte in your browser.

rsvelte supports Svelte 5 components in runes mode only. It does not support Svelte 4 projects
or components in legacy mode, such as those that use `export let` or `$:`. On them, `typecheck`
gives wrong results. The compiler rejects legacy syntax, as the official compiler does with
`runes: true`, and refuses `<svelte:options runes={false} />` as unsupported. The
[README of `@rsvelte/cli`](apps/cli/README.md) lists what each command does with legacy
components. For Svelte 4, use the official tools.

## Layout

| Directory                               | What it holds                                                                                                                             |
| --------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| [`crates/`](crates/README.md)           | The Rust toolchain. Its Vue tools run only in the development command, `rsvelte-dev`                                                      |
| [`examples/`](examples/)                | An example plugin; it builds and is tested with the workspace                                                                             |
| [`corpus/`](corpus/README.md)           | Real files from open-source projects, files written for this one, and the official tools' output for them                                 |
| [`tools/`](tools/README.md)             | TypeScript tools: the fixture runner, the performance gate, …                                                                             |
| [`apps/cli/`](apps/cli/README.md)       | The `@rsvelte/cli` npm package: its user guide, command and changelog                                                                     |
| [`apps/rsvelte/`](apps/rsvelte/)        | The `@rsvelte/rsvelte` npm package: the JavaScript API and the `rsvelte` command. Also the source of the `@rsvelte/eslint-plugin` package |
| [`apps/vscode/`](apps/vscode/README.md) | The Visual Studio Code extension                                                                                                          |
| [`apps/site/`](apps/site/README.md)     | The project site, built with SvelteKit                                                                                                    |

## How it works

- The **kernel** knows no language. It holds sources and spans, a database of derived
  artifacts (computed once per document and shared), and the scheduler that runs tasks.
- Next to it, the **plugin interface** is how a host installs a plugin. The lint runner and the
  document printer are parts that lint and format tasks may use; any other task needs neither.
- A language's **syntax** crate holds its trees and parser; its **semantic** crate analyses those
  trees. Each registers its work as artifacts.
- Each **tool** (compile, lint, format, check) is its own crate. It registers its tasks, which read
  the artifacts they need. Syntax and semantic never depend on a tool, so tools share one parse.
- A **host** (the `rsvelte` and `rsvelte-dev` command lines, the Node addon, the
  WebAssembly build) chooses which tools to register and runs them.

## Correctness and speed

The expected output for the files in `corpus/` comes from the official tools, such as `svelte`,
`prettier`, `eslint` and `svelte-check`. A ledger records which files rsvelte matches,
and a change in it fails the tests. The performance gate compares allocation and instruction
counts with `tools/performance/baseline.json`.

## Commands

```sh
cargo test                                        # Rust tests, the fixture tests included
mise run lint                                     # clippy and rustdoc, every lint denies
mise run fmt                                      # rustfmt on the pinned nightly
pnpm install && pnpm run check                    # TypeScript side: oxfmt, oxlint, knip, tsc, the English prose lint
cargo test -p rsvelte_command_line --test corpus  # compare every corpus unit with the official tools' output
node tools/oracle/oracle.ts run-all               # write rsvelte's output for every corpus unit to actual/, one file per output
node tools/performance/performance.ts ratchet     # the performance gate
cargo run -p rsvelte_command_line --bin rsvelte-dev -- run App.svelte --task svelte.compile/client
```

`rust-toolchain.toml` and `mise.toml` pin the versions. Contributor rules are in
[AGENTS.md](AGENTS.md).
