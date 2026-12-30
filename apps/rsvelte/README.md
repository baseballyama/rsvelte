# @rsvelte/rsvelte

[rsvelte](https://baseballyama.github.io/rsvelte/) is a native toolchain for Svelte 5, written
in Rust. This package has its compiler, formatter, linter and type checker as JavaScript
functions, over a native addon. This release is experimental.

## Install

It needs Node 26 or later. Each release of rsvelte's compiler reproduces the output of one svelte
version, and throws at its first compile when the project has another. This command installs the
package with that version, which `npm view` reads from the package's `peerDependencies`:

```sh
npm install --save-dev --save-exact @rsvelte/rsvelte "svelte@$(npm view @rsvelte/rsvelte peerDependencies.svelte)"
```

`--save-exact` keeps a later install from moving svelte to another version. Update the two
packages together.

npm installs the addon for the machine, such as `@rsvelte/rsvelte-linux-x64-gnu`, as an optional
dependency. Where the addon does not load, as in a browser, the compiler runs WebAssembly.

## With Vite and SvelteKit

Vite's Svelte plugin, [`@sveltejs/vite-plugin-svelte`](https://github.com/sveltejs/vite-plugin-svelte)
7.4.0 or later, takes a compiler in place of `svelte/compiler`. It uses the
compiler for `vite build` and for the development server, hot updates included:

```js
// vite.config.js
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';
import * as compiler from '@rsvelte/rsvelte/compiler';

export default defineConfig({
  plugins: [svelte({ compiler })],
});
```

In SvelteKit 3, add the same option to the options of `sveltekit()`, which forwards it to the
plugin. The adapter here stands for yours:

```js
// vite.config.js
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';
import * as compiler from '@rsvelte/rsvelte/compiler';

export default defineConfig({
  plugins: [sveltekit({ adapter: adapter(), compiler })],
});
```

## In a browser

A bundler that applies the `browser` condition of `exports`, as Vite does, bundles the
WebAssembly build of what the page imports, and emits the module beside the code. The module of
`@rsvelte/rsvelte/compiler` is `rsvelte_bg.wasm`. `@rsvelte/rsvelte/format` and
`@rsvelte/rsvelte/lint` share `rsvelte_tools_bg.wasm`, so a page that only compiles does not
download it. The bundler `esbuild` does not emit the modules, so copy the ones you use beside the
bundle yourself:

```sh
cp node_modules/@rsvelte/rsvelte/generated/wasm/rsvelte_bg.wasm dist/
```

Code that runs in Node loads the addon or the WebAssembly module from the installed package. A
server build that bundles `@rsvelte/rsvelte` into its output still needs the package installed
where it runs.

In a browser, `lint()` rejects a configuration with `jsPlugins`, and `format()` reports an error
where `sortTailwindcss` would sort classes: both need Node. `@rsvelte/rsvelte/check` runs only
in Node.

To type check in a browser, use `@rsvelte/rsvelte/check-files`, which runs only there. Install
`@tsrs/wasm`, TypeScript as a WebAssembly module, beside it. `checkFiles()` takes the whole project
as texts by absolute path, and resolves to the findings of `rsvelte typecheck` in each file:

```js
import { checkFiles } from '@rsvelte/rsvelte/check-files';

const findings = await checkFiles({
  '/tsconfig.json': '{ "compilerOptions": { "strict": true } }',
  '/src/App.svelte': source,
  ...declarations,
});
for (const { code, message, start } of findings['/src/App.svelte'] ?? []) {
  console.log(start, code, message);
}
```

`declarations` are the `package.json` and `.d.ts` files of the packages the project uses, such as
`/node_modules/svelte/package.json`. The check needs those of `svelte`. It blocks its thread, so run
it in a worker.

## The functions

In these examples, `source` is the text of the file. `@rsvelte/rsvelte/compiler` has the API of
`svelte/compiler`, `experimental.async` and `experimental.customRenderer` included. It throws on an
option it does not support, such as `namespace: 'svg'`:

```js
import { compile } from '@rsvelte/rsvelte/compiler';

const { js, css, warnings } = compile(source, { filename: 'Counter.svelte', generate: 'client' });
```

`@rsvelte/rsvelte/format` formats one file as the `format()` of
[oxfmt](https://oxc.rs/docs/guide/usage/formatter) does. It takes the options as an object, with
the keys of `.oxfmtrc.json`, and reads no file:

```js
import { format } from '@rsvelte/rsvelte/format';

const { code, errors } = await format('Counter.svelte', source, { useTabs: true });
```

`@rsvelte/rsvelte/lint` lints one file as `rsvelte lint --format json` does. The configuration is
an object, with the keys of the [oxlint](https://oxc.rs/docs/guide/usage/linter) configuration
file `.oxlintrc.json`, and it reads no file:

```js
import { lint } from '@rsvelte/rsvelte/lint';

const diagnostics = await lint('App.svelte', source, {
  rules: { 'svelte/no-at-html-tags': 'error' },
});
// [{ code: 'svelte(no-at-html-tags)', message: '`{@html}` can lead to XSS attack.', ... }]
```

`@rsvelte/rsvelte/check` type checks the project in the current directory as if the file at the
path held `source`, and returns the problems that `rsvelte typecheck` reports in that file. It reads the project's `tsconfig.json`, and needs a
[TypeScript 7 type checker](https://baseballyama.github.io/rsvelte/guide#typecheck) in the
project's `node_modules`:

```js
import { check } from '@rsvelte/rsvelte/check';

const findings = await check('src/App.svelte', source);
```

The package also has the `rsvelte` command of
[`@rsvelte/cli`](https://www.npmjs.com/package/@rsvelte/cli).
