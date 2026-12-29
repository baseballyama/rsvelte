# rsvelte

rsvelte lints, formats and type checks Svelte 5, TypeScript and JavaScript files with native
programs built from Rust. This release is experimental.

## Install

```sh
npm install --save-dev @rsvelte/cli
```

The first `rsvelte` in a project starts through Node. On macOS and Linux, that run changes the
command in `node_modules` to start the native program, so later runs start about 50 ms sooner. The
package has no install script, so no package manager asks to allow one.

## Use

```sh
npx @rsvelte/cli lint [<path>...]
npx @rsvelte/cli format [<path>...] [--check]
npx @rsvelte/cli typecheck [--fail-on-warnings]
npx @rsvelte/cli help [<command>]
npx @rsvelte/cli version
npx @rsvelte/cli format lint typecheck [<path>...] [--check] [--fail-on-warnings]
```

`npx` runs the project's copy, or downloads one when the project has none. In `package.json`
scripts, the command is `rsvelte`:

```json
{
  "scripts": {
    "lint": "rsvelte lint",
    "format": "rsvelte format",
    "typecheck": "rsvelte typecheck"
  }
}
```

`lint` is [oxlint](https://oxc.rs/docs/guide/usage/linter) with a built-in Svelte linter. It
takes oxlint's options (`rsvelte lint --help`) and reads oxlint's configuration,
`.oxlintrc.json`, or `oxlint.config.ts`, which Node evaluates. oxlint lints each file it lints, and the scripts of a `.svelte` file, with
its own rules. The Svelte linter lints the whole `.svelte` file with the `svelte/*` rules of
[eslint-plugin-svelte](https://sveltejs.github.io/eslint-plugin-svelte/rules/), and runs
`no-unused-vars` and `no-undef` there instead of oxlint, because they read the template. They
take ESLint's options, and `no-unused-vars` follows typescript-eslint's: without options it
ignores no name, where oxlint's ignores names that start with `_`. A
Svelte rule that applies to modules, such as `svelte/no-inspect`, also runs on JavaScript and
TypeScript files.

The configuration turns Svelte rules on and off as it does oxlint's, under the `svelte/`
prefix. They need no `plugins` entry. Each has one of oxlint's categories. By default only the
rules of `correctness` run, as in oxlint:

```json
{
  "categories": { "suspicious": "warn" },
  "env": { "browser": true },
  "rules": { "svelte/no-at-html-tags": "error", "svelte/no-inspect": "off" },
  "settings": { "svelte": { "ignoreWarnings": ["a11y_autofocus"] } }
}
```

The Svelte linter reads `settings.svelte` as eslint-plugin-svelte does, the globals of `env` and
`globals`, and the nearest Svelte configuration above each file, found as `typecheck` finds it
(below). In `.svelte.js` and `.svelte.ts`
modules, oxlint's rules read the runes, such as `$state`, as globals.
Comments such as `// oxlint-disable-next-line` turn off a Svelte rule as they turn off one of
oxlint's. In the markup, write them as HTML comments: `<!-- oxlint-disable-next-line -->`.

A comment in a `<script>` covers only that `<script>`, as in oxlint. This differs from ESLint, where
`/* eslint-disable */` in a `<script>` also covers the markup below it. To turn a rule off in the
markup, write a comment such as `<!-- eslint-disable svelte/no-at-html-tags -->` above it. Both
`rsvelte lint` and eslint-plugin-svelte read the `eslint-` form.

`lint` runs oxlint's [JS plugins](https://oxc.rs/docs/guide/usage/linter/js-plugins), such as
ESLint plugins, that `jsPlugins` names. It starts `node`, version 20.19, 22.12 or later, for them. They read
the files oxlint lints and the scripts of a `.svelte` file, but not its markup. What a plugin logs
goes to standard error. The name `svelte` belongs to the built-in rules, so give
eslint-plugin-svelte another name:

```json
{
  "jsPlugins": [
    "eslint-plugin-playwright",
    { "name": "svelte-js", "specifier": "eslint-plugin-svelte" }
  ],
  "rules": { "playwright/no-focused-test": "error" }
}
```

To run ESLint after rsvelte without reporting a finding twice, use
[`@rsvelte/eslint-plugin`](https://www.npmjs.com/package/@rsvelte/eslint-plugin).

`format` is [oxfmt](https://oxc.rs/docs/guide/usage/formatter) with a built-in Svelte
formatter. It takes oxfmt's options (`rsvelte format --help`) and reads oxfmt's configuration:
`.oxfmtrc.json`, `oxfmt.config.ts`, `.editorconfig` and `.prettierignore`. It runs `node` to
read `oxfmt.config.ts`. It formats each file that oxfmt formats
in Rust, such as TypeScript, JSON, CSS and Markdown files. It formats a `.svelte` file with the
options that oxfmt would give prettier-plugin-svelte, and it sorts imports and formats `/** */`
comments in its scripts as oxfmt does. It also formats the `svelte` code blocks of a Markdown
file. `format` never runs Prettier, so it skips the files that oxfmt hands to Prettier.
Like oxfmt, `format` formats `.svelte` files whatever `svelte` in the configuration says: list
them in `ignorePatterns` to leave them as they are. Also like oxfmt, `format` refuses
a configuration that sets `experimentalTernaries`, which oxc does not print yet. `rsvelte.config`
does not configure `format`.

Where [Vite+](https://viteplus.dev) runs them with `VP_VERSION`, `lint` and `format` read only the
`lint` and `fmt` fields of `vite.config.*`, as oxlint and oxfmt do. They load it with the project's
own `vite-plus`.

With `sortTailwindcss`, `format` sorts Tailwind CSS classes as oxfmt does, with the
[`prettier-plugin-tailwindcss`](https://github.com/tailwindlabs/prettier-plugin-tailwindcss) of
the file's project, run by `node`. In a Svelte file, it sorts the classes of `class` and of the
attributes `sortTailwindcss` names, of the functions it names in the scripts, and of `@apply`.
Install the plugin, version 0.8 or later, in the project: `format` does not ship one, so the
project chooses its version. Without `node` or the plugin, `format` reports an error for each
file whose classes it would sort and formats the others. As with oxfmt, an attribute named by a
regular expression (`/…/`) sorts only in a Svelte file, where the plugin matches it.

`typecheck` checks the project of `tsconfig.json` in the current directory, or next to
`rsvelte.config` when it gives `typescript.check` options, and reports the
type errors that svelte-check reports. In a project that installs `vue`, it also reports those
that `vue-tsc` reports for the `.vue` files the `tsconfig.json` selects. It does not support a Vue
component with props, emits, slots, child components or `v-model` yet: it reports
`check_unsupported` for a TypeScript one and nothing for a JavaScript one. It runs a TypeScript 7 type checker from the project's
`node_modules`. Install one of these:

- [tsrs](https://www.npmjs.com/package/tsrs) (recommended): `npm install --save-dev tsrs`
- TypeScript 7.1 or newer (`typescript`, or `@typescript/native-preview`)

For the Svelte compiler's own errors and warnings, `typecheck` reads `compilerOptions.runes`,
`compilerOptions.experimental.async` and `compilerOptions.warningFilter` from the nearest
configuration above each component, as svelte-check does. In a directory with a `vite.config.*`
that passes options to `sveltekit(...)` or `svelte(...)`, those options win over the
`svelte.config.*` beside it. Otherwise it reads the directory's `svelte.config.js`, `.cjs` or
`.mjs`. It reads the files without running
them, and a value that code computes counts as unset. It reads a `warningFilter` that compares the
warning's `code` or `message` with strings, such as `(w) => !w.code.startsWith('a11y')`.

`lint` exits with the codes of oxlint. It exits with 1 when it finds an error, or a warning
with `--deny-warnings`, or when the configuration is invalid.
`typecheck` exits with 1 when it finds an error, or a warning with `--fail-on-warnings`, and
with 2 when it cannot run.
`format` exits with the codes of oxfmt. It exits with 1 when `--check` finds a file to format
or when the configuration is invalid. It exits with 2 when a file does not format or when no
path matches a file.

Name more than one command to run them together, as `rsvelte format lint typecheck --check` in CI.
The paths go to `lint` and `format`, `--check` goes to `format`, and `--fail-on-warnings` and the
`--config` options go to `typecheck`. To pass other oxlint or oxfmt options, run `lint` or `format` alone. `format`
runs first, and the other commands read what it wrote. Each prints what it prints alone. The
run exits with the worst exit code of its commands. rsvelte reads each leading `lint`, `format` or `typecheck` as a command, so write a
directory named `lint` as `./lint`.

## Editors

`rsvelte lsp` is a language server on standard input and output. For the text in the editor, it
reports what `lint` reports and offers its fixes. It formats as `format` does. After each change, it
reports the errors `typecheck` finds in every file of the project, with the unsaved texts. In Svelte
components it offers TypeScript's features from the checker `typecheck` runs: hover and completion,
references and renames, inlay hints and code lenses, semantic tokens and more. With
`--no-typescript` it leaves them to another server. With `--typescript-files` it offers them in
TypeScript and JavaScript files too, where an imported component has its props' types. There,
the exports of a SvelteKit route file have the types `typecheck` gives them. Use it in an editor
that runs no other TypeScript server. The checker reads the editor's TypeScript
settings. A code lens that counts places runs the command the editor names in the initialization
option `codeLensShowLocationsCommandName`. The symbols of a component
are its elements and the names its scripts declare. The server folds the markup and shows the
documentation of its elements, attributes and character references, as the official Svelte
language server does. It completes and explains Svelte's blocks and tags, such as `{#if}` and
`{@html}`, too. It serves the
snippets of the official Svelte extension: code actions that surround markup with a block, and
completions of SvelteKit's exports in JavaScript and TypeScript files. It expands Emmet
abbreviations such as `ul>li*3` in markup and `m10` in style sheets, as the editor's `emmet`
settings say. A compiler warning that
`typecheck` reports takes a quick fix that adds a `svelte-ignore` comment. The method
`$/extractComponent` moves selected markup to a new component. The
[Visual Studio Code extension](../vscode/README.md) runs the project's `rsvelte lsp`. Another editor can run
`npx rsvelte lsp` in the project directory.

## Svelte 5 runes mode only

rsvelte supports Svelte 5 components in runes mode. It does not support Svelte 4 projects or
components in legacy mode. A component is in legacy mode when it uses `export let`, `$:`,
`$$props` or `$$restProps`, or sets `<svelte:options runes={false} />`. Svelte 5 deprecates
`on:click`, `<slot>` and `createEventDispatcher`. In a runes component, rsvelte treats them as
the official compiler does in runes mode.

On a legacy component:

- `typecheck` gives wrong results. It reports `check_unsupported` for `export let` in a
  TypeScript component and checks nothing else in that file. It reports `$$props`,
  `$$restProps` and the names that `$:` declares as unknown. For a JavaScript component, it can report no error at all, even when svelte-check
  finds one.
- `lint` and `format` accept the legacy syntax. Their results can still differ from the
  official tools, because legacy mode is not supported.

For a Svelte 4 project or legacy components, use the official tools:
[svelte-check](https://www.npmjs.com/package/svelte-check),
[eslint-plugin-svelte](https://www.npmjs.com/package/eslint-plugin-svelte) and
[prettier-plugin-svelte](https://www.npmjs.com/package/prettier-plugin-svelte).

## Configure

rsvelte reads `rsvelte.config.json` (or `.js`, `.ts` and the other module extensions) from
the current directory or the nearest parent directory that has one, for `typecheck`. Each
plugin reads its options from `plugins`:

```json
{
  "plugins": {
    "typescript.check": { "tsconfig": "tsconfig.app.json" }
  }
}
```

A path in the options starts from the directory of the configuration file. `lint` reads
`.oxlintrc.json` and `format` reads `.oxfmtrc.json` instead.

## License

MIT
