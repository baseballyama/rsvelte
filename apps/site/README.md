# rsvelte site

The rsvelte site, a static SvelteKit app. GitHub Pages serves it at
[the project's page](https://baseballyama.github.io/rsvelte/).

| Route           | Purpose                                                                        |
| --------------- | ------------------------------------------------------------------------------ |
| `/`             | What rsvelte is, and how to start                                              |
| `/guide`        | The user guide: the commands, the compiler, the functions and editors          |
| `/rules`        | The rules of `rsvelte lint`, read from `apps/rsvelte/eslint-plugin/rules.json` |
| `/playground`   | Edit a project of several files, and run, lint and format it in the page       |
| `/architecture` | How the toolchain works, for contributors                                      |

The guide repeats the user guides of [`@rsvelte/cli`](../cli/README.md) and
[`@rsvelte/rsvelte`](../rsvelte/README.md); change them together.

## Playground

The playground (`src/lib/playground/`) runs the
[browser host](../../crates/hosts/README.md#browser--webassembly) in a worker. The worker compiles
and lints each file that changed, then rewrites the imports of the compiled modules:

- A relative import names another file of the project.
- An import of `svelte` names the browser build that `scripts/runtime.ts` bundles from the
  installed package.
- Any other package comes from the [`esm.sh`](https://esm.sh) service when the preview runs.

The preview is an isolated frame without the site's origin, so a shared project cannot read the
site's data. Each edit starts a new frame, which replaces the last one after it mounts. The part of
the address after `#` holds the whole project.

After a build without errors, a second worker type checks the project as `rsvelte typecheck` does,
with `@tsrs/wasm`, TypeScript as a WebAssembly module. The problems list has the type errors, which
do not stop the preview. An import of a package other than `svelte` is `any`, since the page has no
types for it.

## Local development

Use the repository's pinned Rust toolchain, the Node and pnpm versions in `mise.toml`, and
wasm-pack 0.15.1. Install from the repository root:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --version 0.15.1 --locked
pnpm install --frozen-lockfile
pnpm --dir apps/site run dev
```

`dev`, `check`, `test` and `build` first run `pnpm run generate`, which builds the WebAssembly
bindings and Svelte's browser build into `generated/`. Git ignores that directory.

`.github/workflows/pages.yml` deploys the site on each push to `main`. It builds with
`PAGES=1`, which serves the site below `/rsvelte`.
