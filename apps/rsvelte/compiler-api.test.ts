// The svelte that runs rsvelte/compiler's output must be the one it reproduces. This file needs no
// binding: compiler.test.ts checks that the binding's VERSION is the svelte installed here.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { VERSION } from 'svelte/compiler';

import { compiler, type Compiler } from './compiler-api.js';

const unused = () => {
	throw new Error('not compiled');
};

/** A binding that reproduces `version` and compiles nothing. */
function binding(version: string): Compiler {
	return { VERSION: version, compile: unused, compileModule: unused, parse: unused };
}

test('the peer range is the svelte the compiler reproduces', () => {
	const manifest = JSON.parse(readFileSync(new URL('package.json', import.meta.url), 'utf8'));
	assert.equal(manifest.peerDependencies.svelte, VERSION);
	assert.equal(manifest.devDependencies.svelte, VERSION);
});

test('another installed svelte stops the compiler and names both versions', () => {
	assert.throws(
		() => compiler(binding('5.63.0'), '5.59.1'),
		/rsvelte\/compiler reproduces svelte 5\.63\.0, but svelte 5\.59\.1 is installed/,
	);
	assert.equal(typeof compiler(binding('5.63.0'), '5.63.0').compile, 'function');
});
