// rsvelte/compiler in Node.js: the official svelte/compiler API over the native addon, or over the
// WebAssembly module where the addon does not load, as in a WebContainer.
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import installed from 'svelte/package.json' with { type: 'json' };

import { compiler } from './compiler-api.js';
import { packageFile } from './package-file.js';
import { wasmBinding } from './wasm-binding.js';

/**
 * The official compiler, for what this one does not reimplement. Loading it takes longer than
 * compiling many components, so only a call to one of these functions does.
 * @returns {typeof import('svelte/compiler')}
 */
const official = () => createRequire(import.meta.url)('svelte/compiler');

/** @type {typeof import('svelte/compiler').migrate} */
export const migrate = (...args) => official().migrate(...args);
/** @type {typeof import('svelte/compiler').parseCss} */
export const parseCss = (...args) => official().parseCss(...args);
/** @type {typeof import('svelte/compiler').preprocess} */
export const preprocess = async (...args) => official().preprocess(...args);
/** @type {typeof import('svelte/compiler').print} */
export const print = (...args) => official().print(...args);
/** @type {typeof import('svelte/compiler').walk} */
export const walk = () => official().walk();

/** @returns {Promise<import('./compiler-api.js').Compiler>} */
async function load() {
	try {
		return (await import('./binding.js')).default;
	} catch (error) {
		// An addon named on purpose, as the tests name theirs, does not fall back.
		if (process.env.RSVELTE_BINDING) throw error;
		try {
			const wasm = await import('#wasm');
			wasm.initSync({ module: readFileSync(packageFile('generated/wasm/rsvelte_bg.wasm')) });
			return wasmBinding(wasm);
		} catch {
			throw error;
		}
	}
}

const binding = await load();

/** The version of svelte whose output this compiler reproduces. */
export const VERSION = binding.VERSION;
export const { compile, compileModule, parse } = compiler(binding, installed.version);
