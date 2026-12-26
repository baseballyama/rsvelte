import assert from 'node:assert/strict';
import { test } from 'node:test';
import { init, parse } from 'es-module-lexer';
import { resolveImport, rewriteImports } from './link.ts';

const names = new Set(['App.svelte', 'lib/Button.svelte', 'lib/state.svelte.ts', 'my file.js']);
const runtime = { svelte: 'svelte-runtime:/svelte.js' };
const resolve = (specifier: string, importer = 'App.svelte') =>
	resolveImport(specifier, importer, names, runtime);

test('rewrites static, re-exporting and literal dynamic imports only', async () => {
	await init();
	const code = `import a from './a.js'; export * from "./b.js"; import('./c.js'); import(name); import.meta.url; './a.js';`;
	assert.equal(
		rewriteImports(code, parse(code)[0], (specifier) => specifier.toUpperCase()),
		`import a from './A.JS'; export * from "./B.JS"; import("./C.JS"); import(name); import.meta.url; './a.js';`,
	);
});

test('finds project files as a bundler does', () => {
	assert.equal(resolve('./lib/Button.svelte'), 'playground:/lib/Button.svelte');
	assert.equal(resolve('../App.svelte', 'lib/Button.svelte'), 'playground:/App.svelte');
	for (const specifier of ['./state.svelte', './state.svelte.js', './state.svelte.ts'])
		assert.equal(resolve(specifier, 'lib/Button.svelte'), 'playground:/lib/state.svelte.ts');
	assert.throws(() => resolve('./Missing.svelte'), /Cannot find \.\/Missing\.svelte/);
});

test('takes Svelte from the runtime and other packages from npm', () => {
	assert.equal(resolve('svelte'), 'svelte-runtime:/svelte.js');
	assert.throws(() => resolve('svelte/compiler'), /does not run in the playground/);
	assert.equal(resolve('date-fns/format'), 'https://esm.sh/date-fns/format?external=svelte');
	assert.equal(resolve('https://example.com/a.js'), 'https://example.com/a.js');
});
