// Runs the generated WebAssembly build; `pnpm run generate` builds it.

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import declarations from '#generated/declarations.json' with { type: 'json' };
import * as bindings from '#generated/wasm/rsvelte_browser.js';
import runtime from '#generated/runtime.json' with { type: 'json' };
import { examples, untidy } from './examples.ts';
import { Builder, nameProblem } from './project.ts';
import { checkTypes } from './types.ts';

bindings.initSync({
	module: readFileSync(new URL('../../../generated/wasm/rsvelte_browser_bg.wasm', import.meta.url)),
});
const builder = new Builder(bindings, runtime);

for (const { label, files } of examples.filter((example) => example !== untidy))
	test(`the example "${label}" builds without problems and is formatted`, async () => {
		const build = await builder.build(files);
		assert.deepEqual(
			Object.values(build.files).flatMap(({ problems }) => problems),
			[],
		);
		assert.equal(Object.keys(build.modules ?? {}).length, files.length);
		assert.deepEqual(await checkTypes(bindings.FilesCheck, declarations, files), {});
		for (const file of files)
			if (!file.name.endsWith('.json')) assert.equal(builder.format(file), file.text);
	});

test('the untidy example runs, has findings and changes when formatted', async () => {
	const [file] = untidy.files;
	const { files, modules } = await builder.build(untidy.files);
	const rules = files['App.svelte']!.problems.map(({ rule }) => rule);
	assert.deepEqual(rules, ['no-unused-vars', 'svelte/button-has-type']);
	assert.notEqual(modules, undefined);
	assert.notEqual(builder.format(file!), file!.text);
});

test('strips types, and links a component to a stylesheet, data and a script', async () => {
	const { modules, files } = await builder.build([
		{
			name: 'App.svelte',
			text: `<script lang="ts">
  import './a.css';
  import data from './data.json';
  import { double } from './double';
  const n: number = data.n;
</script>
{double(n)}`,
		},
		{ name: 'a.css', text: 'p { color: red }' },
		{ name: 'data.json', text: '{ "n": 1 }' },
		{ name: 'double.ts', text: 'export const double = (n: number): number => n * 2;' },
	]);
	assert.deepEqual(
		files['App.svelte']?.problems.filter((p) => p.severity === 'error'),
		[],
	);
	assert.match(modules?.['playground:/App.svelte'] ?? '', /playground:\/double\.ts/);
	assert.doesNotMatch(modules?.['playground:/double.ts'] ?? 'number', /number/);
	assert.equal(modules?.['playground:/data.json'], 'export default {"n":1};');
});

test('reports a type error in the file that has it, and accepts imports without types', async () => {
	const found = await checkTypes(bindings.FilesCheck, declarations, [
		{
			name: 'App.svelte',
			text: `<script lang="ts">
  import './a.css';
  import data from './data.json';
  import Child from './Child.svelte';
  import confetti from 'canvas-confetti';
  confetti();
</script>
<Child count={data.n} />`,
		},
		{
			name: 'Child.svelte',
			text: `<script lang="ts">
  let { count }: { count: number } = $props();
</script>
{count}`,
		},
		{ name: 'a.css', text: 'p { color: red }' },
		{ name: 'data.json', text: '{ "n": "1" }' },
	]);
	assert.deepEqual(Object.keys(found), ['App.svelte']);
	assert.deepEqual(
		found['App.svelte']?.map(({ rule, severity, start }) => ({ rule, severity, start })),
		[{ rule: 'TS2322', severity: 'error', start: { line: 8, column: 8 } }],
	);
});

test('an error in one file withholds the modules and marks its place', async () => {
	const { modules, files } = await builder.build([
		{ name: 'App.svelte', text: `<script>\n  import A from './Missing.svelte';\n</script>\n<A />` },
	]);
	assert.equal(modules, undefined);
	const [problem] = files['App.svelte']!.problems;
	assert.deepEqual(problem?.start, { line: 2, column: 17 });
	assert.match(problem?.message ?? '', /Cannot find/);
});

test('names a file with an extension the playground can run', () => {
	assert.equal(nameProblem('lib/Button.svelte', []), undefined);
	assert.equal(nameProblem('state.svelte.ts', []), undefined);
	for (const name of ['Button', '.svelte', '/a.js', 'a//b.js', '../a.js', 'a b.js'])
		assert.notEqual(nameProblem(name, []), undefined, name);
	assert.match(nameProblem('App.svelte', ['App.svelte']) ?? '', /Another file/);
});
