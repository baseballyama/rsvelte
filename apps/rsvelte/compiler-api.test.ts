// The svelte that runs rsvelte/compiler's output must be the one it reproduces. This file needs no
// binding: compiler.test.ts checks that the binding's VERSION is the svelte installed here.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { VERSION } from 'svelte/compiler';

import { compiler, type Compiler, type Outcome } from './compiler-api.js';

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

const COMPILED: Outcome = ['', '{"version":3,"sources":[],"names":[],"mappings":""}', '[]', ''];

/** A binding that gives `outcome` for every component and records the `css` it was given. */
function compiling(outcome: Outcome, given: unknown[] = []): Compiler {
	const compile = (...options: unknown[]) => (given.push(options[7]), outcome);
	return { VERSION, compile, compileModule: unused, parse: unused };
}

/** The outcome of an error that svelte raises before it asks `before`. */
function failing(before?: 'runes' | 'css'): Outcome {
	const at = { line: 1, column: 0, character: 0 };
	return [JSON.stringify({ code: 'js_parse_error', message: 'x', start: at, end: at, before })];
}

test('a function for runes is asked with the filename as given, and its answer is checked', () => {
	const rsvelte = compiler(compiling(COMPILED), VERSION);
	const asked: unknown[] = [];
	const runes = (answer: unknown) => (options: { filename: string }) => {
		asked.push(options.filename);
		return answer;
	};
	const filename = '/project/src/App.svelte';
	for (const answer of [true, undefined]) {
		rsvelte.compile('', { filename, rootDir: '/project', runes: runes(answer) });
	}
	assert.throws(
		() => rsvelte.compile('', { filename, runes: runes(false) }),
		/takes `runes` only as true/,
	);
	rsvelte.compile('', { runes: runes(true) });
	assert.deepEqual(asked, [filename, filename, filename, '(unknown)']);
});

test('the runes and css functions are not asked for an error svelte raises before them', () => {
	for (const [before, expected] of [
		['runes', []],
		['css', ['runes']],
		[undefined, ['runes', 'css']],
	] as const) {
		const rsvelte = compiler(compiling(failing(before)), VERSION);
		const asked: string[] = [];
		const options = {
			runes: () => (asked.push('runes'), true),
			css: () => (asked.push('css'), 'external'),
		};
		assert.throws(() => rsvelte.compile('', options), { name: 'CompileError' });
		assert.deepEqual(asked, expected, String(before));
	}
});

test('an option the component sets is taken over the function for it, as svelte takes it', () => {
	for (const [sets, expected] of [
		['css', ['runes']],
		['runes', ['css']],
		['css runes', []],
	] as const) {
		const outcome: Outcome = ['', COMPILED[1], '[]', sets];
		const rsvelte = compiler(compiling(outcome), VERSION);
		const asked: string[] = [];
		rsvelte.compile('', {
			runes: () => (asked.push('runes'), true),
			css: () => (asked.push('css'), 'external'),
		});
		assert.deepEqual(asked, expected, sets);
	}
});

/** A compile that asks for the stylesheet's hash. */
const hashes: Compiler['compile'] = (...options) => {
	options[9]?.('App', 'App.svelte', 'p {}');
	return COMPILED;
};

const throws = (message: string) => () => {
	throw new Error(message);
};

test('cssHash is asked once for two compiles, and its error waits for the css function', () => {
	const rsvelte = compiler({ ...compiling(COMPILED), compile: hashes }, VERSION);
	const asked: string[] = [];
	const css = () => (asked.push('css'), 'injected');
	rsvelte.compile('', { css, cssHash: () => (asked.push('cssHash'), 'a') });
	assert.deepEqual(asked, ['cssHash', 'css']);
	assert.throws(() => rsvelte.compile('', { css, cssHash: throws('hash') }), /hash/);
	assert.throws(() => rsvelte.compile('', { css: throws('css'), cssHash: throws('hash') }), /css/);
	assert.throws(() => rsvelte.compile('', { cssHash: () => '1a' }), /valid CSS class name/);
});

test('a customElement function is compiled with again only when it asks for one', () => {
	for (const [answer, expected] of [
		[false, [undefined]],
		[true, [undefined, true]],
	] as const) {
		const given: unknown[] = [];
		const compile = (...options: unknown[]) => (given.push(options[8]), COMPILED);
		const rsvelte = compiler({ VERSION, compile, compileModule: unused, parse: unused }, VERSION);
		rsvelte.compile('', { customElement: () => answer });
		assert.deepEqual(given, expected, String(answer));
	}
	const rsvelte = compiler(compiling(COMPILED), VERSION);
	assert.throws(() => rsvelte.compile('', { customElement: () => undefined }), /only as a boolean/);
});

test('a css function is compiled with again only when it asks for another css', () => {
	for (const [answer, expected] of [
		['external', [undefined]],
		['injected', [undefined, 'injected']],
	] as const) {
		const given: unknown[] = [];
		const rsvelte = compiler(compiling(COMPILED, given), VERSION);
		rsvelte.compile('', { css: () => answer });
		assert.deepEqual(given, expected, answer);
	}
});

test("compileModule ignores a component's options and never asks a function for one, as svelte does", () => {
	const rsvelte = compiler(binding(VERSION), VERSION);
	let asked = 0;
	for (const option of [false, () => (asked++, false)]) {
		const options = {
			filename: 'a.svelte.js',
			runes: option,
			customElement: option,
			cssHash: option,
		};
		assert.throws(() => rsvelte.compileModule('', options), /not compiled/);
	}
	assert.equal(asked, 0);
});

test('an option of another type stops the compiler and is named', () => {
	const rsvelte = compiler(binding(VERSION), VERSION);
	for (const [name, value, type] of [
		['css', 1, 'string'],
		['cssHash', 'a', 'function'],
		['customElement', 'a', 'boolean'],
		['dev', 1, 'boolean'],
		['generate', true, 'string'],
		['hmr', 'yes', 'boolean'],
		['preserveWhitespace', 0, 'boolean'],
	] as const) {
		const message = `rsvelte/compiler takes \`${name}\` only as a ${type}`;
		assert.throws(() => rsvelte.compile('', { [name]: value }), { message });
	}
	assert.throws(() => rsvelte.compileModule('', { dev: 1 }), /takes `dev` only as a boolean/);
	const absent = { css: null, dev: null, generate: undefined };
	assert.throws(() => rsvelte.compile('', absent), /not compiled/);
});
