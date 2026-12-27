# rsvelte site

The rsvelte site, a static SvelteKit app. GitHub Pages serves it at
[the project's page](https://baseballyama.github.io/rsvelte/).

| Route           | Purpose                                                                        |
| --------------- | ------------------------------------------------------------------------------ |
| `/`             | What rsvelte is, and how to start                                              |
| `/guide`        | The user guide: the commands, the compiler, the functions and editors          |
| `/rules`        | The rules of `rsvelte lint`, read from `apps/rsvelte/eslint-plugin/rules.json` |
| `/playground`   | Edit a project of several files, and run, lint and format it in the page       |
| `/benchmarks`   | The time and the memory of rsvelte next to other tools                         |
| `/architecture` | How the toolchain works, for contributors                                      |

The guide repeats the user guides of [`@rsvelte/cli`](../cli/README.md) and
[`@rsvelte/rsvelte`](../rsvelte/README.md); change them together. The benchmarks repeat the
[repository's README](../../README.md#speed), also to change together.

## Playground

The playground (`src/lib/playground/`) runs the published `@rsvelte/rsvelte` in a worker, through
the package's [browser entries](../rsvelte/README.md#in-a-browser). The worker compiles
each file that changed, after `@tsrs/wasm` erases the types of a `.ts` file, then rewrites the
imports of the compiled modules:

- A relative import names another file of the project.
- An import of `svelte` names the browser build that `scripts/runtime.ts` bundles from the
  installed package.
- Any other package comes from the [`esm.sh`](https://esm.sh) service when the preview runs.

The preview is an isolated frame without the site's origin, so a shared project cannot read the
site's data. Each edit starts a new frame, which replaces the last one after it mounts. The part of
the address after `#` holds the whole project.

A second worker then lints the files, and type checks a project that builds without errors, as
`rsvelte lint` and `rsvelte typecheck` do. The preview does not wait for it, since the linter and
TypeScript take longer to load than the compiler. The problems list has the type errors, which do
not stop the preview. An import of a package other than `svelte` is `any`, since the page has no
types for it.

## Local development

Use the Node and pnpm versions in `mise.toml`. Install from the repository root:

```sh
pnpm install --frozen-lockfile
pnpm --dir apps/site run dev
```

`dev`, `check`, `test` and `build` first run `pnpm run generate`, which writes Svelte's browser
build and its types into `generated/`. Git ignores that directory.

`.github/workflows/pages.yml` deploys the site on each push to `main`. It builds with
`PAGES=1`, which serves the site below `/rsvelte`.
