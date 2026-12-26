# @rsvelte/rsvelte

## 0.11.0

### Minor Changes

- 497b2c8: `rsvelte lint`, `rsvelte lsp` and `lint()` now run the JS plugins of `jsPlugins` with `node`, as oxlint does. Before, they ignored the option without a word. A plugin that does not load fails the run. So does a plugin named `svelte`, the name of the built-in rules: give it an alias.

  The rules of oxlint now read a `<script lang="ts">` without an import or export as a module, as Svelte does.

### Patch Changes

- d161ff9: The README of `@rsvelte/rsvelte` shows how to use the compiler for the development server of Vite and SvelteKit, not only for `vite build`.
- 052b075: The content mapper the packages ship is now `rsvelte-content-mapper`, in place of `rsvelte-svelte-content-mapper`. Native TypeScript reads the documents of every language rsvelte checks through this one program. A configuration that names the old program in the `contentMapper` option of `svelte.check` needs the new name.
- 5d510bf: `rsvelte typecheck` gives a generic component the constructor svelte-check gives it, which makes a `SvelteComponent`. TypeScript now infers the props of `render(GenericComponent, { ... })` from `@testing-library/svelte`, where it reported TS7006 before.
- 5e6c489: `rsvelte typecheck` checks the Vue components of a project that installs `vue`, as `vue-tsc` does, with nothing to configure. The `vue` option of `vue.check` now defaults to the project's package.
- 5e7397c: The Vue type check reads each component through the content mapper, as `vue-tsc` reads it through its language plugin. A project check now selects the `.vue` files its `tsconfig.json` includes. The check reads a JavaScript component as JavaScript: an import of one reports TS7016 without `allowJs`, and reads its typed default export with it.

## 0.10.0

### Minor Changes

- bafdd72: `compile` in `@rsvelte/rsvelte/compiler` now takes `css: 'injected'`, which puts the stylesheet in the module as `svelte/compiler` does, and the `svelte.compile` plugin of `rsvelte` takes `css` too.
- c5f12e1: `compile` in `@rsvelte/rsvelte/compiler` now returns the source map of the stylesheet as `css.map`, the one `svelte/compiler` returns, with a preprocessor's map merged under it. `rsvelte lsp` gives it in its answer to `$/getCompiledCode`.

### Patch Changes

- d71bc91: `compile` and `rsvelte lint` decide faster that an element is static when no interactivity schema names it, such as a `div`.
- ea743a8: The compiler now rejects a class expression named `eval` or `arguments`, such as `const C = class eval {};`, with `js_parse_error`, as svelte 5.62.0 does.
- db4ae62: `@rsvelte/rsvelte/compiler` now loads its addon or WebAssembly module in a server build that bundles the package, as Vite's `ssr.noExternal` does, from the installed package.
- 6caa81e: `compile` in `@rsvelte/rsvelte/compiler` takes a function for `css`, which gets `{ filename }` and returns `'injected'` or `'external'`, as `svelte/compiler` does.
- 1ede1ae: The compiler reads U+2028, U+00A0, the byte order mark and the other spaces of JavaScript's `\s` as whitespace in a `<style>`, as Svelte does. It used to reject such a sheet or read the space as part of a name. A declaration value that holds a character from U+0080 to U+009F no longer crashes the compiler.
- ffaee85: `compile` in `@rsvelte/rsvelte/compiler` now leaves out an `{:else}` of `{#each}` that renders nothing, such as one of only whitespace, as `svelte/compiler` does. The client then creates no empty fallback effect.
- add89b7: `parse` in `@rsvelte/rsvelte/compiler` is faster again. The compiler writes each script's tree in one pass instead of two, and keeps the shapes of objects from one component to the next.
- 933f8f8: `parse` sends the keys of each kind of object once instead of with every tree, which cuts the
  instructions that parsing a component with the package takes by about 15%.
- e1a9d79: `parse` in `@rsvelte/rsvelte/compiler` is faster: it revives the values JSON cannot hold only in a tree that has them, and writes the tree's JSON with less work.
- ecc4f08: `parse` in `@rsvelte/rsvelte/compiler` is faster than `svelte/compiler`'s: the compiler hands the tree to JavaScript as numbers and small tables instead of JSON, and JavaScript builds the same objects from them.
- 91ec358: The compiler reads a snippet's parameters and type parameters with the JavaScript parser, as Svelte 5.62 does. A parenthesis or an angle bracket inside a string, a template, a regular expression or a comment no longer ends the list, so `{#snippet row(a = ')')}` compiles. A list that runs to the end of the input reports `unexpected_eof`.
- 20490e3: The compiler reads a `<!--` or `-->` in a `<style>` as a CSS token, as Svelte 5.62 does. A `</style>` after a `<!--` now ends the style sheet, and a rule between the two applies.
- f44cb3d: `compile` keeps each text of a component as one token, and `rsvelte lint` splits it into words only when a rule reads them.
- 0776751: The compiler reports a template literal that never closes where Svelte does. The error now points one character after the `` ` `` or `}` where the unfinished part starts.
- efc764a: A `:has(...)` that holds only `:global(...)` selectors, such as `.a:has(:global(.b))`, now counts as used when its element has no element inside it, as in Svelte. It no longer gets the `css_unused_selector` warning.
- b783efd: `rsvelte format` now keeps a block that is a component's only markup on one line where it fits, such as `{#if open} <p>open</p> {/if}`, as prettier-plugin-svelte does.
- b8a4c19: `rsvelte format` now refuses a `<svelte:element>` without a `this` value, with svelte's `svelte_element_missing_this` error, as prettier-plugin-svelte does. The parser raises the error, so compile, check and lint report it where svelte's parser does, and the language server still folds the document and lists its symbols.
- 9650760: `rsvelte format` and `rsvelte lint` are faster. The release builds the programs and the addon for Node with profile-guided optimization, trained on format, lint and typecheck.
- 8f07ddd: The compiler follows three more changes of Svelte 5.62. `parse` gives a script every HTML comment before it, with its position. A TypeScript class may declare a method's overloads beside a field of the same name. `{@render}` may call a snippet through `apply`, `bind` or `call`.
- f446547: A TypeScript import of a Vue component with a TypeScript `<script setup>` now reads the component's default export, as `vue-tsc` does. It no longer reports that the component is not a module. `vue-tsc` exports a generic component differently, and so it does with the macros `defineEmits`, `defineExpose`, `defineModel` and `defineSlots`. The type check does not support those components yet.

## 0.9.0

No changes in this release.

## 0.8.0

### Minor Changes

- c59f59d: `@rsvelte/rsvelte` is on npm: rsvelte's `compiler`, `format` and `lint` APIs and the `rsvelte` command, over a native addon.
