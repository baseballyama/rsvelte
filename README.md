# rsvelte (experimental)

A native toolchain for Svelte 5, written in Rust: compile, lint, format and type check. It reads each
file once and keeps immutable trees and a database of facts derived from them. A task computes
only what it needs, one file per thread.

![ESLint on one thread, ESLint with `--concurrency=auto` and `rsvelte lint`, with the same rules on a large open-source Svelte project: 24.5 s, 7.2 s and 0.09 s](.github/assets/lint.gif)

All three lint [`shadcn-svelte`](https://github.com/huntabyte/shadcn-svelte). ESLint uses one thread by default.

![Format check of 1,681 components with the same options: `prettier` 11.99 s; `oxfmt` 58 ms; `tidy` 21 ms; `rsvelte format` 15 ms](.github/assets/format.gif)

All four check the Svelte files of `shadcn-svelte`. The first `rsvelte` after an install
starts through Node and takes 48 ms. Later runs start the program itself, as the video shows.

![Type check with `svelte-check` and `rsvelte typecheck`, first both on TypeScript 7, then both on `tsrs`: 9.1 s and 3.1 s, then 8.3 s and 2.0 s](.github/assets/typecheck.gif)

All four type check [`flowbite-svelte`](https://github.com/themesberg/flowbite-svelte). The time of `svelte-check` includes about 0.6 s
to generate SvelteKit's types, which `rsvelte typecheck` reads as they are.

![Compile 1,678 components with `svelte/compiler` and `@rsvelte/rsvelte/compiler`: 5.25 s and 708 ms on 1 thread, 1.12 s and 58 ms on 16 threads](.github/assets/compile.gif)

One script calls the `compile` of each package for every component of `shadcn-svelte`, once for the browser and once for the server.
It measures the compile alone, without the start of Node. On 1 thread, rsvelte is 7 times as fast; on 16 threads, 19 times.
rsvelte on 16 threads is 90 times as fast as `svelte/compiler` on its usual 1 thread.

![Build with Vite, first with `svelte/compiler`, then with `@rsvelte/rsvelte/compiler`: 4.90 s and 1.87 s](.github/assets/build.gif)

Vite builds an app of 697 components of `shadcn-svelte`: those that need neither SvelteKit nor a package in legacy mode.

Each command ran alone, and the videos play them in real time. The memory is the peak of all the processes that a command starts.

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
