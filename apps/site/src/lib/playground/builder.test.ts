// Runs the WebAssembly builds of the package, as a page does.

import assert from 'node:assert/strict';
import { test } from 'node:test';
import declarations from '#generated/declarations.json' with { type: 'json' };
import runtime from '#generated/runtime.json' with { type: 'json' };
import { examples, mistyped, tour, untidy } from './examples.ts';
import { Builder } from './builder.ts';
import { formatFile } from './format.ts';
import { lintFiles } from './lint.ts';
import { mergeProblems, type Problem } from './problems.ts';
import { checkTypes } from './types.ts';

const builder = new Builder(runtime);
const rules = (problems: Problem[] = []) => problems.map(({ rule }) => rule);

for (const { label, files } of examples.filter(
	(example) => ![tour, mistyped, untidy].includes(example),
))
	test(`the example "${label}" builds without problems and is formatted`, async () => {
		const build = await builder.build(files);
		assert.deepEqual(
			Object.values(build.files).flatMap(({ problems }) => problems),
			[],
		);
		assert.equal(Object.keys(build.modules ?? {}).length, files.length);
		assert.deepEqual(Object.values(await lintFiles(files)).flat(), []);
		assert.deepEqual(await checkTypes(declarations, files), {});
		const code = files.filter(({ name }) => !name.endsWith('.json'));
		assert.deepEqual(
			await Promise.all(code.map(formatFile)),
			code.map(({ text }) => text),
		);
	});

test('every tool has something to do in the first example, which runs', async () => {
	assert.equal(examples[0], tour);
	const { modules, files } = await builder.build(tour.files);
	assert.notEqual(modules, undefined);
	assert.deepEqual(rules(files['App.svelte']?.problems), ['css_unused_selector']);
	assert.deepEqual(rules((await lintFiles(tour.files))['App.svelte']), ['no-unused-vars']);
	assert.deepEqual(rules((await checkTypes(declarations, tour.files))['App.svelte']), ['TS2322']);
	const [app, counter] = tour.files;
	assert.notEqual(await formatFile(app!), app!.text);
	assert.equal(await formatFile(counter!), counter!.text);
});

test('the type check example has a type error of each kind, and nothing else', async () => {
	const { modules, files } = await builder.build(mistyped.files);
	assert.notEqual(modules, undefined);
	assert.deepEqual(
		Object.values(files).flatMap(({ problems }) => problems),
		[],
	);
	assert.deepEqual(Object.values(await lintFiles(mistyped.files)).flat(), []);
	const found = await checkTypes(declarations, mistyped.files);
	assert.deepEqual(Object.keys(found), ['App.svelte']);
	assert.deepEqual(
		found['App.svelte']!.map(({ rule, start }) => [rule, start.line]),
		[
			['TS2322', 8],
			['TS2551', 13],
			['TS2741', 17],
		],
	);
	assert.deepEqual(
		await Promise.all(mistyped.files.map(formatFile)),
		mistyped.files.map(({ text }) => text),
	);
});

test('the untidy example runs, has findings and changes when formatted', async () => {
	const [file] = untidy.files;
	const { modules } = await builder.build(untidy.files);
	const { 'App.svelte': found } = await lintFiles(untidy.files);
	assert.deepEqual(rules(mergeProblems(found!)), ['no-unused-vars', 'svelte/button-has-type']);
	assert.notEqual(modules, undefined);
	assert.notEqual(await formatFile(file!), file!.text);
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
	const found = await checkTypes(declarations, [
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
