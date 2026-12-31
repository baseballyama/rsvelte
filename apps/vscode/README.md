# rsvelte for Visual Studio Code

The extension shows the problems `rsvelte lint` and `rsvelte typecheck` find in Svelte,
TypeScript and JavaScript files as you type, fixes the lint's, and formats files as
`rsvelte format` does. In Svelte components, it offers TypeScript's hover and completion. It runs `rsvelte lsp`, the
language server of the [`@rsvelte/cli`](../cli/README.md) that each workspace folder installs, so
the editor and the folder's scripts run the same version:

```sh
npm install --save-dev @rsvelte/cli
```

rsvelte does not run in a folder without `@rsvelte/cli`. The output channel "rsvelte" says why a folder
has no server. To run another program, set `rsvelte.path` in your user settings; a workspace
cannot set it.

## What it does

- Highlighting: Svelte components, and Svelte code blocks in Markdown, with the grammar of the
  official Svelte extension. It also indents, comments and closes brackets as that extension does.
- Problems: what `rsvelte lint` reports, for the text in the editor, saved or not, with
  oxlint's configuration (`.oxlintrc.json` and the others oxlint reads). The language server of
  oxlint reports them, with the Svelte rules of rsvelte.
- Type errors: what `rsvelte typecheck` reports when run in the workspace folder, in every file
  of the project, with the texts in the editor, saved or not. As for `rsvelte typecheck`, the
  folder needs a `tsconfig.json` and TypeScript 7.1 installed. They follow each change after a
  short pause.
- TypeScript in Svelte components: hover, completion and signature help, definitions and
  references, highlights, renames, calls, inlay hints, code lenses and the colors of names. They
  come from the TypeScript 7.1 that `rsvelte typecheck` runs, which reads each component as the
  type check does, with VS Code's TypeScript settings: `typescript.inlayHints.parameterNames.enabled`
  and the others turn on the hints, and `typescript.referencesCodeLens.enabled` the lenses. To let TypeScript start that reader, rsvelte writes a small package to
  `node_modules/.cache/rsvelte/`; it does not change your `tsconfig.json`.
- Components in TypeScript and JavaScript files: hover shows a component's props, definitions
  and references include Svelte files, a rename changes them too, and completion imports a
  component. VS Code's own TypeScript answers in these files too and reads no component, so it
  still shows its own hover beside rsvelte's, and reports error 2614 where a file imports a name
  that a component exports.
- Highlights in markup: both tags of an element, and the keywords of a block such as `{#if}`. A
  rename of an element changes both of its tags.
- Folding in Svelte components: elements, blocks such as `{#if}`, comments, `<!-- #region -->`
  blocks, and the imports, functions and objects of the code, as the Svelte extension folds them.
- Symbols in Svelte components: each element in the outline, named by its tag, `id` and classes,
  with the names its scripts declare. The search for symbols in the workspace finds those names
  too.
- Hover in the markup of Svelte components: the documentation of HTML elements, attributes and
  their values, and the character a reference such as `&amp;` stands for, as the Svelte
  extension shows them.
- Snippets of the Svelte extension: select markup and pick "Surround with if block" or another
  block among the refactors. In a JavaScript or TypeScript file, `kitLoad`, `kitActions`,
  `kitEndpoint` and `kitParamMatcher` complete to SvelteKit's exports.
- SvelteKit routes: in a project that depends on `@sveltejs/kit`, the explorer's "SvelteKit
  Files" menu on a folder creates `+page.svelte`, `+layout.server.ts` and the other route
  files, with the text the Svelte extension writes for a JavaScript or TypeScript project.
- Extract Component: select markup and pick "rsvelte: Extract the selection to a component".
  The new component gets the markup and copies of the scripts and the style sheet, and the
  component imports it in place of the markup.
- Fixes: oxlint's quick fixes and its fix of all problems, and a fix that silences a Svelte
  compiler warning with a `svelte-ignore` comment. To fix on save:

  ```json
  { "editor.codeActionsOnSave": { "source.fixAll.oxc": "explicit" } }
  ```

- Format: what `rsvelte format` writes when run in the workspace folder, with oxfmt's
  configuration.

It lints as oxc's extension does, with Svelte files too, so turn that one off in the
folder: with both, rsvelte still works, but each problem shows twice.

It replaces the
[Svelte extension](https://marketplace.visualstudio.com/items?itemName=svelte.svelte-vscode):
disable that one, or each hover, completion and problem shows twice. To leave the TypeScript
features in components to another extension, set `"rsvelte.typescript": "off"`.

It runs only in a trusted workspace, because it runs the workspace's program and configuration
files. A JavaScript or TypeScript configuration, or one with `jsPlugins`, needs `node` on the `PATH` that
the editor sees.
After you upgrade `@rsvelte/cli`, or change a file that a configuration imports or a Tailwind CSS
stylesheet, run "rsvelte: Restart the language server". A file that does not format, such as one
that does not parse, stays unchanged; `rsvelte format` prints why.

## Settings and commands

| Setting                | Default | Purpose                                                |
| ---------------------- | ------- | ------------------------------------------------------ |
| `rsvelte.enable`       | `true`  | Run rsvelte in the workspace folder                    |
| `rsvelte.path`         |         | The program to run instead of the folder's             |
| `rsvelte.typescript`   | `on`    | Offer TypeScript's features for Svelte components      |
| `rsvelte.trace.server` | `off`   | Log the messages with the server in the output channel |

The `svelte.plugin.*` settings of the Svelte extension turn single features off, under the same
names: `svelte.plugin.css.hover.enable`, or `svelte.plugin.css.enable` for the whole style sheet
part. `svelte.plugin.svelte.compilerWarnings` hides a compiler warning or shows it as an error.
They change what the editor shows, not what `rsvelte typecheck` prints. Format options come from
oxfmt's configuration, so `svelte.plugin.svelte.format.config.*` has no effect.

An [Emmet](https://docs.emmet.io) abbreviation, such as `ul>li*3` in a component's markup or `m10` in
its CSS, SCSS, Less or Sass, expands from the completion list, as the `emmet.*` settings of Visual
Studio Code say. `svelte.plugin.html.completions.emmet` and `svelte.plugin.css.completions.emmet`
turn that off.

The commands are "rsvelte: Restart the language server", "rsvelte: Show the output" and, in a
Svelte component, "rsvelte: Show the compiled code", which opens the JavaScript the component
compiles to for the browser beside it, and "rsvelte: Show the compiled CSS", which opens its
scoped style sheet. "rsvelte: Find the places that import this file" lists the
imports, exports and `import()` calls in the workspace that name the file in the editor. "rsvelte:
Find the places that use this component" lists the imports of the component and where they are
used, from the type checker.

## Develop

```sh
node --run build        # bundle dist/extension.cjs
node --run package      # dist/rsvelte.vsix, for `code --install-extension`
node --run test         # the program lookup
cargo build -p rsvelte_command_line -p rsvelte_content_mapper --bins
node --run test:editor  # a real editor, with the debug build
```

`test:editor` runs the files the package ships and downloads Visual Studio Code into `generated/`; `VSCODE_VERSION=stable` tests the latest
release instead of the oldest one `engines` accepts. `test/editor/features.ts` uses each feature and command
once, so add a check there with a new one. Other editors can run `rsvelte lsp` too: it
talks on standard input and output.
