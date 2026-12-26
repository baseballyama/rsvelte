// @rsvelte/rsvelte/lint lints a document as `rsvelte lint --format json` lints the same file with
// the same configuration. RSVELTE_BINDING names the built addon and RSVELTE_COMMAND the
// executable; crates/hosts/node's test builds both and runs this file.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

import { lint } from './lint.js';

/** The diagnostics `rsvelte lint --format json` prints for `text` as the file `name`. */
function lintedByCommand(name: string, text: string, config: object) {
	const executable = process.env.RSVELTE_COMMAND;
	assert.ok(executable, 'RSVELTE_COMMAND names the rsvelte executable');
	const directory = mkdtempSync(join(tmpdir(), 'rsvelte-lint-'));
	try {
		writeFileSync(join(directory, name), text);
		writeFileSync(join(directory, '.oxlintrc.json'), JSON.stringify(config));
		const { error, stdout, stderr } = spawnSync(executable, ['lint', '--format', 'json', name], {
			cwd: directory,
			encoding: 'utf8',
		});
		if (error) throw error;
		assert.ok(stdout, stderr);
		return JSON.parse(stdout).diagnostics;
	} finally {
		rmSync(directory, { recursive: true, force: true });
	}
}

const DOCUMENTS = {
	'a.svelte':
		'<script>\n\tdebugger;\n\tlet a = $state(1);\n</script>\n\n{@html a}\n<img src="x">\n',
	'b.svelte.ts': 'debugger;\n$inspect(1);\n',
	'c.svelte': '<p>{a +}</p>\n',
};

for (const config of [
	{},
	{
		rules: {
			'svelte/no-at-html-tags': 'error',
			'svelte/no-inspect': 'warn',
			'no-debugger': 'off',
		},
	},
]) {
	for (const [name, text] of Object.entries(DOCUMENTS)) {
		test(`lint() reports for ${name} with ${JSON.stringify(config)} what rsvelte lint does`, async () => {
			const diagnostics = await lint(name, text, config);
			assert.deepEqual(diagnostics, lintedByCommand(name, text, config));
		});
	}
}

test('lint() reports a Svelte rule in a component', async () => {
	const diagnostics = await lint('a.svelte', '{@html a}\n', {
		rules: { 'svelte/no-at-html-tags': 'error' },
	});
	assert.deepEqual(
		diagnostics.map((d) => [d.code, d.severity, d.labels[0]?.span.offset]),
		[['svelte(no-at-html-tags)', 'error', 0]],
	);
});

for (const config of [
	{ rules: { 'svelte/nope': 'error' } },
	{ rules: 1 },
	{ jsPlugins: ['./missing.js'] },
]) {
	test(`lint() rejects the configuration ${JSON.stringify(config)}`, async () => {
		await assert.rejects(lint('a.svelte', '', config));
	});
}

test('lint() runs a JS plugin', async () => {
	const directory = mkdtempSync(join(tmpdir(), 'rsvelte-lint-'));
	try {
		const plugin = join(directory, 'plugin.mjs');
		writeFileSync(
			plugin,
			`export default { meta: { name: 'demo' }, rules: { program: {
				create: (context) => ({ Program: (node) => context.report({ node, message: 'linted' }) }),
			} } };`,
		);
		const diagnostics = await lint('a.svelte', '<script>\n\tlet a;\n</script>\n', {
			jsPlugins: [plugin],
			rules: { 'demo/program': 'error', 'no-unused-vars': 'off' },
		});
		assert.deepEqual(
			diagnostics.map(({ code, message }) => [code, message]),
			[['demo(program)', 'linted']],
		);
	} finally {
		rmSync(directory, { recursive: true, force: true });
	}
});
