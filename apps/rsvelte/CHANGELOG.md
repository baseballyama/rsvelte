# @rsvelte/rsvelte

## 0.16.0

### Minor Changes

- 8502401: Support svelte's `experimental.customRenderer` option and the `customRenderer` attribute of `<svelte:options>`. The compiler takes `true`, a module or a function that returns one for each file, as svelte does. `rsvelte lint` and `rsvelte typecheck` read the option from the project's Svelte configuration.

### Patch Changes

- 5d4f1af: Make `parse` faster: the release now also optimizes the addon for the code that hands the syntax tree to JavaScript.

## 0.15.0

### Minor Changes

- 7088740: `compile` and `compileModule` support Svelte's `experimental.async` option: `await` in a component's script, in its markup and in a rune module, for the client and the server.

### Patch Changes

- b68fbfa: A TypeScript function without a body, such as `declare function f(): void`, no longer clashes with another declaration of its name, as in svelte's parser.

## 0.14.2

No changes in this release.

## 0.14.1

### Patch Changes

- cdb980f: `compile` reports `expected_token` at an `as` or `satisfies` in a JavaScript template expression that a lexer error follows, as svelte does, instead of the lexer error.

  `lint` reports typescript-eslint's parsing error for a stray decorator or modifier, a field named `constructor`, an optional chain's tagged template and a dynamic import with three arguments.

  `format` keeps such a script as written, as Prettier does.

- 9e3065c: `compile` and `compileModule` of `@rsvelte/rsvelte/compiler` pass less through the JavaScript engine: one thread compiles a set of components 3 to 7% faster.
- ed2a2a3: `compile` in `@rsvelte/rsvelte/compiler` is about 6% faster on Linux arm64. The release now also optimizes the native addon for `compile`.
- d976412: `compile` in `@rsvelte/rsvelte/compiler` is about 3% faster, and up to 19% faster for a component of one element. It now sets up its internal tables once for each process instead of on every call.
- 7419178: `compile`, `compileModule` and `parse` of `@rsvelte/rsvelte/compiler` no longer end the Node process on markup or expressions nested thousands of levels deep.
- 73f8ae6: With `allowJs`, `typecheck` gives a JavaScript component of a linked package its own types where a file of that package imports it through `#imports`, `paths` or the package's own name. Before, an import of the component gave `any` or a TS7016 error.

## 0.14.0

### Patch Changes

- 01b6df7: `typecheck` reads a JavaScript component that TypeScript does not load as svelte-check does. It has the type your `declare module '*.svelte'` declares, or `any`. Checked JavaScript now reports TS7016 for such a component in a comment such as `/** @import C from "./C.svelte" */` too. JavaScript that `checkJs` does not check no longer reports it.
- 789f7da: `typecheck` reports TS2665 for a `declare module "…"` that augments an untyped component, as svelte-check does.
- 06a3d8c: `typecheck` loads the JavaScript components TypeScript loads. With `allowJs` a linked package's component keeps its type where the package's own files import it. Without `allowJs` and `noImplicitAny` a component outside `include` is `any`.
- 9da722a: `typecheck` reports no TS7016 for the import of an untyped component that `@ts-ignore`, `@ts-expect-error` or `@ts-nocheck` silences.
- b4b6e5e: `typecheck` accepts enums, namespaces, ambient modules and parameter properties in a TypeScript script that your Svelte config turns into JavaScript first. That is the case with `vitePreprocess({ script: true })`, with `svelte-preprocess`, or with no Svelte config at all.

## 0.13.0

### Patch Changes

- e431237: `compile` places parentheses where svelte does, by svelte's precedence rules and not by the source. It wraps a function, class or object expression that it calls or reads from, such as `new (function () {})()` and `({}).x`. It wraps a unary or update expression after `await`, as in `await (-x)`, and it wraps every comma sequence. It drops the parentheses the source puts around a function where svelte drops them, so `(function () {})()` keeps one pair and `f((() => 1))` prints `f(() => 1)`.
- ae588ad: `compile` in `@rsvelte/rsvelte/compiler` takes a function for `runes`. It calls the function with `{ filename }`, as `svelte/compiler` does, and takes `true` or `undefined` as the answer.
- 1ceb229: `compile` no longer reports `const_tag_invalid_reference` for a snippet inside an element or a block in a component's content. Such a snippet stays in the content and reads its `{const}` and `{@const}` declarations, as in svelte's output. The error is now raised for every snippet inside a snippet that sits directly in the component, such as one in another component or in a boundary. There, too, svelte's output throws.
- c07e5fa: `compile` erases a `declare accessor` member from a `.svelte.ts` module, as TypeScript's emit does, and no longer reports a parse error for it.
- 31da6d0: With `hmr: true`, `compile` for the server writes the `<!---->` after a component that stands alone in its block, as svelte does. Without it, the development server logged a `hydration_mismatch` warning.
- 288c8a6: `@rsvelte/rsvelte/compiler` starts faster in Node: it loads the official compiler only when a program calls `migrate`, `parseCss`, `preprocess`, `print` or `walk`.
- a614865: `compile` writes a `<select>` as svelte 5.63 does. The client template holds `multiple` when the element has a spread or a dynamic `multiple`, which `$.set_multiple` then applies. A `bind:value` on a `<select>` and a `bind:group` keep the selected values in state through `$.proxy_selection`. On the server, the hydration marker at the end of an `<optgroup>` or `<select>` with rich content is `<!---->`. A checkbox with `bind:group` also renders there when the bound value is `undefined`.
- 3d78461: `typecheck` reports TS7016 in a JavaScript component that TypeScript checks because of `checkJs` or `@ts-check`.
- c2c7460: `typecheck` reports TS7016 where a type names an untyped component with `import("…")`, as svelte-check does.
- 85b6c7a: `typecheck` finds a component of a package that a script imports when the project has no component of its own. It reported TS2307 for the import.
- 342c365: `typecheck` reads a component by the declaration beside it, such as `C.svelte.d.ts`, as svelte-check does. Wrong, missing and unknown props of a packaged JavaScript component such as `svelte-fa`'s are now reported.
- 95271fa: `typecheck` reads a package's JavaScript component as `any` where `noImplicitAny` is off, as TypeScript does.
- ec09e75: `typecheck` reads an import of an untyped JavaScript component as `any` where it kept a type: a component with `export let`, and a component of a package with `allowJs`. Uses of the import no longer give errors beside its TS7016.

## 0.12.0

### Minor Changes

- b2467be: `@rsvelte/rsvelte/check-files` type checks a project in a browser. `checkFiles()` takes the files of
  the project as texts and resolves to the findings of `rsvelte typecheck`. It needs the package
  `@tsrs/wasm`.
- e3cfda8: `@rsvelte/rsvelte/format` and `@rsvelte/rsvelte/lint` now run in a browser. They share one
  WebAssembly module, apart from the compiler's, so a page that only compiles downloads no more than
  before. `jsPlugins` and `sortTailwindcss` need Node, and give an error in a browser.
- 4ddd8f8: rsvelte now targets Svelte 5.63.0. The compiler reads the new `$state.deep` and `$derived.deep` runes, evaluates a destructuring pattern from left to right, and binds `focused` on `<svelte:window>`, `<svelte:document>` and `<svelte:body>`. It rejects `await` in the binding pattern of a block or a derived. `rsvelte lint` and the compiler warn about `<audio>` and `<video>` that start by themselves with sound.

### Patch Changes

- 0c668ba: `compile` and `ts.compile` keep the quotes of each directive, as svelte and TypeScript do. In a `.svelte.ts` module, a string that opens a namespace after the type erasure prints as a directive.
- 4b6a5d1: `compile` prints parentheses where svelte prints them. A literal before a property access or call gets a pair, such as `("a").length`. A directive prints bare wherever it lands. Erasing a type assertion around an optional chain joins the chain to the link after it. `ts.compile` keeps a string statement as written, keeps the pair a comment needs after `return`, and puts a space before a tagged template's template.
- 5c12bce: `lint` and `typecheck` use less memory. On Linux, `lint` no longer asks for 2 MB pages: on 16 threads it held 57 MiB instead of 225 MiB for `shadcn-svelte`. `typecheck` now starts at most 2 type checker processes instead of 4, which took about 40% off its peak. To use more, set `processes` in the options of `typescript.check`.
- aaf9241: `svelte/no-navigation-without-resolve` no longer reports a safe link read from an array or object that the component also gives to a rune, as in `let team = $state(data.teams[0])`. The same holds for an object whose snippet it renders, as in `{@render item.icon?.()}`.
- 61054b5: `typecheck` no longer reports TS7016 for an import that reaches the declaration of a package's component, such as `copy.svelte.d.ts`, when the project also reads the component itself. This affected the icons of `@tabler/icons-svelte`.
- 61054b5: `typecheck` no longer runs the content mappers that the project's `tsconfig.json` names or inherits, such as the `@sveltejs/ts-content-mapper` that svelte-check needs with TypeScript 7.1. A project with that setting was slow to check, because the mapper read each component a second time.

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
