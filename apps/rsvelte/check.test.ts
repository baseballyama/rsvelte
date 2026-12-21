// @rsvelte/rsvelte/check reports for a document what `rsvelte typecheck` reports for the same file
// with that text. RSVELTE_BINDING names the built addon, whose directory has the content mapper,
// and RSVELTE_COMMAND the executable; crates/hosts/node's test builds them and runs this file.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';

import { check } from './check.js';

const RIGHT = '<script lang="ts">\n\tconst n: number = 1;\n</script>\n{n}\n';

/** Each has its own text on disk in the project, which is `RIGHT` in every other file. */
const DOCUMENTS = {
	'A.svelte':
		'<script lang="ts">\n\timport { s } from \'./other\';\n\tconst é: number = s;\n</script>\n{é}{b}\n',
	'Bom.svelte': '﻿<script lang="ts">const n: number = "";</script>\n{n}\n',
	'Unparsed.svelte': '<p>{a +}</p>\n',
	'Warned.svelte':
		'<script lang="ts">\n\tconst n: number = "";\n</script>\n<img src="a.png" />{n}\n',
	'module.ts': 'export const m: number = "";\n',
};

const here = process.cwd();
const packages = join(import.meta.dirname, '../../node_modules');
let project = '';

before(() => {
	project = realpathSync(mkdtempSync(join(tmpdir(), 'rsvelte-check-')));
	mkdirSync(join(project, 'node_modules'));
	for (const [name, installed] of [
		['typescript', join(packages, 'typescript-7')],
		['svelte', join(import.meta.dirname, 'node_modules/svelte')],
	] as const) {
		symlinkSync(realpathSync(installed), join(project, 'node_modules', name), 'junction');
	}
	const compilerOptions = {
		module: 'esnext',
		moduleResolution: 'bundler',
		strict: true,
		skipLibCheck: true,
		noEmit: true,
		types: [],
	};
	writeFileSync(
		join(project, 'tsconfig.json'),
		JSON.stringify({ compilerOptions, exclude: ['Outside.svelte'] }),
	);
	writeFileSync(join(project, 'other.ts'), "export const s = '';\nexport const t: number = s;\n");
	writeFileSync(join(project, 'Outside.svelte'), RIGHT);
	for (const name of Object.keys(DOCUMENTS)) writeFileSync(join(project, name), onDisk(name));
	process.chdir(project);
});

after(() => {
	process.chdir(here);
	rmSync(project, { recursive: true, force: true });
});

function onDisk(name: string) {
	return name.endsWith('.ts') ? 'export {};\n' : RIGHT;
}

/** What `rsvelte typecheck` prints for `name` when the file on disk has `text`. */
function checkedByCommand(name: string, text: string) {
	const executable = process.env.RSVELTE_COMMAND;
	assert.ok(executable, 'RSVELTE_COMMAND names the rsvelte executable');
	writeFileSync(join(project, name), text);
	try {
		const { error, stdout } = spawnSync(executable, ['typecheck'], { encoding: 'utf8' });
		if (error) throw error;
		assert.match(stdout, /^other\.ts\(2,14\): error TS2322/m);
		return [...stdout.matchAll(/^([^(\n]+)\((\d+),(\d+)\): (error|warning) (\S+): (.*)$/gm)]
			.filter(([, file]) => file === name)
			.map(([, , ...rest]) => rest.join(' '));
	} finally {
		writeFileSync(join(project, name), onDisk(name));
	}
}

for (const [name, text] of Object.entries(DOCUMENTS)) {
	test(`check() reports for ${name} what rsvelte typecheck does`, async () => {
		const findings = (await check(name, text)).map(({ severity, code, message, start }) => {
			const [first] = message.split('\n');
			return [start.line + 1, start.character + 1, severity, code, first].join(' ');
		});
		assert.notEqual(findings.length, 0);
		assert.deepEqual(findings, checkedByCommand(name, text));
	});
}

test("check() reports the Svelte compiler's warnings before TypeScript's errors", async () => {
	const found = await check('Warned.svelte', DOCUMENTS['Warned.svelte']);
	assert.deepEqual(
		found.map(({ severity, code }) => `${severity} ${code}`),
		['warning a11y_missing_attribute', 'error TS2322'],
	);
});

test('check() reports nothing for a document that has no error', async () => {
	assert.deepEqual(await check('A.svelte', RIGHT), []);
});

test('check() takes an absolute path, and checks at the same time as another', async () => {
	const [wrong, right] = await Promise.all([
		check(join(project, 'A.svelte'), DOCUMENTS['A.svelte']),
		check('A.svelte', RIGHT),
	]);
	assert.deepEqual(
		wrong.map(({ code }) => code),
		['TS2322', 'TS2304'],
	);
	assert.deepEqual(right, []);
});

for (const [name, text, message] of [
	['Outside.svelte', RIGHT, /the project does not select it/],
	['Missing.svelte', RIGHT, /Missing\.svelte/],
	[
		'A.svelte',
		'<svelte:options runes={false} />\n<script lang="ts">export let a = 1;</script>\n',
		/not supported/,
	],
] as const) {
	test(`check() rejects ${name}: ${message}`, async () => {
		await assert.rejects(check(name, text), message);
	});
}
