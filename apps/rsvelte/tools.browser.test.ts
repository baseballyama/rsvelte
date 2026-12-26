// rsvelte/format and rsvelte/lint as a browser runs them, over the WebAssembly module:
// `node --conditions=browser --import ./browser.ts --test tools.browser.test.ts`. format.test.ts and
// lint.test.ts compare the same functions over the addon with the command.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { format } from '@rsvelte/rsvelte/format';
import { lint } from '@rsvelte/rsvelte/lint';

test('the browser entries are the ones under test', () => {
	for (const name of ['format', 'lint']) {
		assert.match(import.meta.resolve(`@rsvelte/rsvelte/${name}`), /\.browser\.js$/);
	}
});

for (const [name, text, options, expected] of [
	[
		'a.svelte',
		'<script lang="ts">\nlet a:number=1\n</script>\n<p   class="x">{a}</p>\n',
		{ useTabs: true },
		'<script lang="ts">\n\tlet a: number = 1;\n</script>\n\n<p class="x">{a}</p>\n',
	],
	['b.ts', "const b  =  {c:'d'}\n", {}, 'const b = { c: "d" };\n'],
	['c.css', 'a{color:red}\n', {}, 'a {\n  color: red;\n}\n'],
] as const) {
	test(`format() formats ${name}`, async () => {
		assert.deepEqual(await format(name, text, options), { code: expected, errors: [] });
	});
}

test('format() reports where a text does not parse', async () => {
	const text = 'let a = ;\n';
	const { code, errors } = await format('a.ts', text);
	assert.equal(code, text);
	const [error, ...more] = errors;
	assert.deepEqual(more, []);
	assert.ok(error);
	const { severity, labels, codeframe } = error;
	assert.equal(severity, 'Error');
	assert.equal(labels[0]?.start, text.indexOf(';'));
	assert.match(String(codeframe), /a\.ts/);
});

for (const [name, text] of [
	['a.svelte', '<p class="p-1 m-1"></p>\n'],
	['a.jsx', '<p className="p-1 m-1" />;\n'],
] as const) {
	test(`format() cannot sort the Tailwind CSS classes of ${name}`, async () => {
		const { code, errors } = await format(name, text, { sortTailwindcss: {} });
		assert.equal(code, text);
		assert.match(String(errors[0]?.message), /sortTailwindcss needs Node\.js/);
	});
}

test('lint() runs the Svelte rules and the JavaScript rules in a component', async () => {
	const text = '<script>\n\tdebugger;\n</script>\n\n{@html "a"}\n';
	const diagnostics = await lint('a.svelte', text, {
		rules: { 'svelte/no-at-html-tags': 'error', 'no-debugger': 'warn' },
	});
	assert.deepEqual(
		diagnostics
			.map((d) => [d.code, d.severity, d.filename, d.labels[0]?.span.offset])
			.toSorted((a, b) => Number(a[3]) - Number(b[3])),
		[
			['eslint(no-debugger)', 'warning', 'a.svelte', text.indexOf('debugger')],
			['svelte(no-at-html-tags)', 'error', 'a.svelte', text.indexOf('{@html')],
		],
	);
});

for (const name of ['a.ts', 'b.svelte.ts', 'c.js']) {
	test(`lint() lints ${name}, one of several documents in one page`, async () => {
		const diagnostics = await lint(name, 'debugger;\n');
		assert.deepEqual(
			diagnostics.map((d) => [d.code, d.filename]),
			[['eslint(no-debugger)', name]],
		);
	});
}

for (const config of [
	{ rules: { 'svelte/nope': 'error' } },
	{ rules: 1 },
	{ jsPlugins: ['./plugin.js'] },
]) {
	test(`lint() rejects the configuration ${JSON.stringify(config)}`, async () => {
		await assert.rejects(lint('a.svelte', '', config));
	});
}
