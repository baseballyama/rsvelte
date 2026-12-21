// rsvelte/compiler in a browser: the official svelte/compiler API over the WebAssembly module,
// which the bundler emits beside the code that imports it.
import init, * as wasm from '#wasm';
import { VERSION as INSTALLED } from 'svelte/compiler';

import { compiler } from './compiler-api.js';
import { wasmBinding } from './wasm-binding.js';

// What this compiler does not reimplement, from the official one.
export { migrate, parseCss, preprocess, print, walk } from 'svelte/compiler';

await init();
const binding = wasmBinding(wasm);

/** The version of svelte whose output this compiler reproduces. */
export const VERSION = binding.VERSION;
export const { compile, compileModule, parse } = compiler(binding, INSTALLED);
