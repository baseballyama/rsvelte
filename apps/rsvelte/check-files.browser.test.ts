// rsvelte/check-files as a browser runs it, over the WebAssembly modules:
// `node --conditions=browser --import ./browser.ts --test check-files.browser.test.ts`.
import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

import { checkFiles } from '@rsvelte/rsvelte/check-files';

const installed = dirname(fileURLToPath(import.meta.resolve('svelte/package.json')));
const svelte = Object.fromEntries(
	['package.json', ...globSync(['*.d.ts', 'types/index.d.ts'], { cwd: installed })].map((name) => [
		`/node_modules/svelte/${name}`,
		readFileSync(join(installed, name), 'utf8'),
	]),
);

/** Each finding's code, message and text, by file, without the files that have none. */
async function check(files: Record<string, string>) {
	const found = Object.entries(await checkFiles({ ...svelte, ...files }));
	return Object.fromEntries(
		found
			.filter(([, findings]) => findings.length > 0)
			.map(([path, findings]) => [
				path,
				findings.map(({ code, message, start, end }) => {
					const lines = String(files[path]).split('\n');
					assert.equal(start.line, end.line);
					return [code, message, lines[start.line]?.slice(start.character, end.character)];
				}),
			]),
	);
}

test('checkFiles() finds nothing in a project without errors', async () => {
	const found = await check({
		'/App.svelte': `<script lang="ts">
	import { writable } from 'svelte/store';
	import Child from './Child.svelte';
	import { counter } from './counter.svelte.js';
	const store = writable(1);
	let element: HTMLElement | undefined = $state();
</script>

<Child name="a" />
<button bind:this={element} onclick={(event) => event.currentTarget.blur()}>{$store}</button>
{counter.count}
`,
		'/Child.svelte': `<script lang="ts">
	let { name }: { name: string } = $props();
</script>

<p>{name}</p>
`,
		'/counter.svelte.ts': 'export const counter = $state({ count: 0 });\n',
		'/Plain.svelte': '<script>\n\tlet a = 1;\n\ta = "b";\n</script>\n\n{a}\n',
	});
	assert.deepEqual(found, {});
});

test('checkFiles() places an error of a component and of a module in its own text', async () => {
	const found = await check({
		'/App.svelte': `<script lang="ts">
	import Child from './Child.svelte';
	const n: number = 'é😀';
</script>

<Child name={n} />
<p>{n.missing}</p>
`,
		'/Child.svelte':
			'<script lang="ts">\n\tlet { name }: { name: string } = $props();\n</script>\n\n{name}\n',
		'/module.ts': 'export const s: string = 1;\n',
	});
	assert.deepEqual(found, {
		'/App.svelte': [
			['TS2322', "Type 'string' is not assignable to type 'number'.", 'n'],
			['TS2322', "Type 'number' is not assignable to type 'string'.", 'name'],
			['TS2339', "Property 'missing' does not exist on type 'number'.", 'missing'],
		],
		'/module.ts': [['TS2322', "Type 'number' is not assignable to type 'string'.", 's']],
	});
});

test('checkFiles() reports a value read as a store that is none, at the read', async () => {
	const found = await check({
		'/App.svelte': '<script lang="ts">\n\tconst a = 1;\n</script>\n\n{$a}\n',
	});
	const [[code, message, text] = []] = found['/App.svelte'] ?? [];
	assert.deepEqual([code, text], ['TS2769', '$a']);
	assert.match(String(message), /^Cannot use 'a' as a store\./);
});

test('checkFiles() keeps an error whose end the projection adds', async () => {
	const found = await check({
		'/App.svelte': '<script lang="ts">\n\tconst a = 1;\n</script>\n\n<p {...a as number}></p>\n',
	});
	assert.deepEqual(
		found['/App.svelte']?.map(([code]) => code),
		['TS2698'],
	);
});

test("checkFiles() reports the Svelte compiler's errors and warnings", async () => {
	const found = await check({
		'/Broken.svelte': '<p>{a +}</p>\n',
		'/Warned.svelte': '<img src="a.png">\n',
		'/App.svelte':
			'<script lang="ts">\n\timport Broken from \'./Broken.svelte\';\n</script>\n\n<Broken />\n',
	});
	assert.deepEqual(
		Object.entries(found).map(([path, findings]) => [path, findings.map(([code]) => code)]),
		[
			// Nothing is known of a component that does not parse.
			['/App.svelte', ['TS2306']],
			['/Broken.svelte', ['js_parse_error', 'check_rejected']],
			['/Warned.svelte', ['a11y_missing_attribute']],
		],
	);
});

test('checkFiles() reads the tsconfig.json of the project', async () => {
	const files = { '/a.ts': 'export function f(a) {\n\treturn a;\n}\nf() satisfies any;\n' };
	const strict = await check(files);
	assert.deepEqual(
		strict['/a.ts']?.map(([code]) => code),
		['TS7006', 'TS2554'],
	);
	const compilerOptions = { module: 'esnext', moduleResolution: 'bundler', strict: false };
	const loose = await check({ ...files, '/tsconfig.json': JSON.stringify({ compilerOptions }) });
	assert.deepEqual(
		loose['/a.ts']?.map(([code]) => code),
		['TS2554'],
	);
});

test('checkFiles() rejects what it cannot check', async () => {
	await assert.rejects(checkFiles({ '/a.ts': '' }), /the files hold no .*svelte/);
	await assert.rejects(
		check({ '/a.ts': '', '/tsconfig.json': '{ "compilerOptions": { "module": "nope" } }' }),
		/TS6046/,
	);
	await assert.rejects(
		check({ '/A.svelte': '<p></p>', '/A.svelte.ts': 'export {};' }),
		/cannot be checked together/,
	);
});
