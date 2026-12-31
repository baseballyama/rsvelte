# rsvelte

## 0.16.0

### Patch Changes

- 61b2fbf: The extension starts beside oxc's extension, and in a workspace with two folders that each install `@rsvelte/cli`. Before, the second language server to start failed with "command `oxc.fixAll` already exists".
- e6cd494: Follow Visual Studio Code's TypeScript settings in Svelte components again. A newer Visual Studio Code also has `js/ts.*` settings, whose defaults hid the `typescript.*` settings you wrote, such as `typescript.inlayHints.parameterNames.enabled`. In a workspace with more than one folder, the settings of each folder now count too.

## 0.15.0

No changes in this release.

## 0.14.2

No changes in this release.

## 0.14.1

No changes in this release.

## 0.14.0

### Minor Changes

- 549541e: `rsvelte lsp` completes the custom properties of global style sheets in the style sheet of a component, as `var(--name)`. `svelte.plugin.css.globals` names the files, such as `src/app.css,src/theme/**/*.css`.
- afcf7ff: `rsvelte lsp` puts an import in a new `<script>` when a component has none. Before, the import went into the markup and broke it. `svelte.plugin.svelte.defaultScriptLanguage` set to `ts` makes that script TypeScript, for "Extract Component" too.
- 3940d01: `rsvelte lsp` completes the props of a component in its tag, and the values of a prop in quotes, as in `<Button kind="" />`.
- 0857ddb: `rsvelte lsp` completes Svelte's blocks and tags, such as `{#if}` and `{@html}`, and shows what each does on hover. It also completes event modifiers and `@component` comments. `svelte.plugin.svelte.completions.enable` and `svelte.plugin.svelte.hover.enable` turn this off.

### Patch Changes

- 273321f: `rsvelte lsp` completes in markup that does not parse yet, such as `{user.}`, `{}` or `<Butt`. Before, one unfinished tag or expression stopped the completions from TypeScript in the whole markup.
- a2e3064: `rsvelte lsp` offers names to import at the end of a word typed in the markup, such as `{format}` or `<Button />`. Before, it offered them only inside the word.
- 0f7d620: `rsvelte lsp` no longer hangs now and then when the editor stops it, for example right after it started.

## 0.13.0

### Minor Changes

- c504c6a: `rsvelte lsp` now expands Emmet abbreviations such as `ul>li*3` in a component's markup, and follows the editor's `emmet.*` settings. `svelte.plugin.html.completions.emmet` turns it off.
- 2397520: `rsvelte lsp` expands Emmet abbreviations such as `m10` in a component's style sheet. It also completes a half-typed style sheet, such as `p { col`, which got no completions before.
- 1719f38: `rsvelte lsp` lists the functions, variables and types of a component's scripts in the outline, and finds them among the symbols of the workspace. `svelte.plugin.typescript.documentSymbols.enable` and `svelte.plugin.typescript.workspaceSymbols.enable` turn this off.
- a9045e8: The Visual Studio Code extension shows components in TypeScript and JavaScript files: the types of their props, and definitions, references, renames and completions that reach Svelte files. A type error that VS Code's own TypeScript reports too shows once. This needs the new `@rsvelte/cli`, whose `rsvelte lsp` offers these answers to an editor that sets the initialization option `typescriptFiles` to `components`.

### Patch Changes

- 07954fd: `rsvelte lsp` shows the types of `{#each}` items, event parameters and component props. It showed `any` for them, because the checker did not read the declarations `rsvelte typecheck` adds. Going to the definition of a component opens its file. Completion and hover name a component `Button`, not `Button__SvelteComponent_`.

## 0.9.0

### Minor Changes

- 54a86d7: `rsvelte lsp` now follows the `svelte.plugin.*` settings of the official Svelte extension, which turn single features off, such as `svelte.plugin.css.hover.enable`. `svelte.plugin.svelte.compilerWarnings` hides a compiler warning or shows it as an error. A change of these settings, or of the editor's TypeScript settings, now takes effect in Visual Studio Code without a restart.

## 0.8.1

### Patch Changes

- 8f2787e: The extension keeps the display name "rsvelte Language Tools", because the Visual Studio Marketplace rejects "rsvelte" as taken.

## 0.8.0

### Minor Changes

- 913d9a4: The Visual Studio Code extension moves selected markup to a new component, as the Extract Component command of the official Svelte extension does. `rsvelte lsp` writes the new component and its import.
- 7c41d9c: `rsvelte lsp` now shows the call hierarchy of a function in a component: the functions it calls, and the functions of the component that call it.
- a29d4d1: `rsvelte lsp` now shows TypeScript's code lenses in components, which count the references and implementations of a name, and the Visual Studio Code extension shows those places when you click one.
- fe21aff: `rsvelte lsp` now answers `$/getCompiledCode` with the JavaScript and the style sheet an open component compiles to, and the Visual Studio Code extension's "rsvelte: Show the compiled code" opens that JavaScript beside the component.
- e7dd6b4: `rsvelte lsp` now answers `$/getComponentReferences` with the imports of a component in the workspace and the places that use them, from the type checker. The Visual Studio Code extension's "rsvelte: Find the places that use this component" lists them.
- 991330f: `rsvelte lsp` now answers `$/getFileReferences` with the imports, exports and `import()` calls in the workspace that name a file, and the Visual Studio Code extension's "rsvelte: Find the places that import this file" lists them.
- 0a1db60: `rsvelte lsp` now shows TypeScript's inlay hints in components and follows the editor's TypeScript settings, such as `typescript.inlayHints.parameterNames.enabled` and the quote style of an added import.
- 5bb934e: `rsvelte lsp` now colors the names in components by what TypeScript knows of them, in the script and the markup.
- ebb22d2: `rsvelte lsp` now serves the snippets of the official Svelte extension. Code actions surround the selected markup with a block, and `kitLoad` and the other SvelteKit snippets complete in JavaScript and TypeScript files.
- 90313e7: `rsvelte lsp` now offers a quick fix that silences a Svelte compiler warning. It writes a `svelte-ignore` comment before the element, block or statement that holds the warning, as the official server does.
- 0cfb446: The Visual Studio Code extension creates SvelteKit route files from the explorer, as the official Svelte extension does. `rsvelte lsp` writes their text for the project, in JavaScript or TypeScript, for the installed SvelteKit.
- 73ea1c2: The Visual Studio Code extension has a command that shows the scoped style sheet a component compiles to, as the official Svelte extension does.
- be44278: The Visual Studio Code extension now highlights Svelte components and Svelte code blocks in Markdown, with the grammar of the official Svelte extension. It also indents, comments and closes brackets in components as that extension does.
- 3043bd3: The extension replaces rsvelte Language Tools 0.7 on the Visual Studio Marketplace and Open VSX. It no longer bundles a language server: it runs `rsvelte lsp` from the `@rsvelte/cli` that each workspace folder installs. The settings of 0.7, such as `rsvelte.languageServer.path` and `svelte.plugin.*`, no longer apply.
- 30176b2: The Visual Studio Code extension now replaces the official Svelte extension rather than yielding to it. `rsvelte.typescript` takes `on` or `off`; the old default `auto`, which left the TypeScript features to that extension, no longer exists. The extension warns when you also have the Svelte extension.

### Patch Changes

- 74d93cf: The first import that a TypeScript fix of `rsvelte lsp` adds to a component's script is now indented as the script's other lines, as the official Svelte language server indents it.

## 0.1.0

### Minor Changes

- 8685369: `rsvelte lsp` now offers TypeScript's fixes and import organizing in components, beside the lint fixes.
- 937d4a5: `rsvelte lsp` now rewrites the relative imports in components when the editor renames or moves a file or folder.
- fc83f1f: `rsvelte lsp` now writes an element's end tag after its `>` or a `</`, as the official Svelte language server does.
