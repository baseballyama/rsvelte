// @rsvelte/rsvelte/format formats a document as `rsvelte format` formats the same file with the
// same options. RSVELTE_BINDING names the built addon and RSVELTE_COMMAND the executable;
// crates/hosts/node's test builds both and runs this file.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

import { format } from './format.js';

/** What `rsvelte format` writes for `text` as the file `name`, with `.oxfmtrc.json` `options`. */
function formattedByCommand(name: string, text: string, options: object) {
	const executable = process.env.RSVELTE_COMMAND;
	assert.ok(executable, 'RSVELTE_COMMAND names the rsvelte executable');
	const directory = mkdtempSync(join(tmpdir(), 'rsvelte-format-'));
	try {
		writeFileSync(join(directory, name), text);
		writeFileSync(join(directory, '.oxfmtrc.json'), JSON.stringify(options));
		const { error, status, stderr } = spawnSync(executable, ['format', name], {
			cwd: directory,
			encoding: 'utf8',
		});
		if (error) throw error;
		assert.equal(status, 0, stderr);
		return readFileSync(join(directory, name), 'utf8');
	} finally {
		rmSync(directory, { recursive: true, force: true });
	}
}

const DOCUMENTS = {
	'a.svelte': '<script lang="ts">\nlet a:number=1\n</script>\n<p   class="x">{a}</p>\n',
	'b.ts': "const b  =  {c:'d'}\n",
	'c.css': 'a{color:red}\n',
};

for (const options of [{}, { singleQuote: true, useTabs: true, printWidth: 40 }]) {
	for (const [name, text] of Object.entries(DOCUMENTS)) {
		test(`format() formats ${name} with ${JSON.stringify(options)} as rsvelte format does`, async () => {
			const result = await format(name, text, options);
			assert.deepEqual(result.errors, []);
			assert.equal(result.code, formattedByCommand(name, text, options));
			assert.notEqual(result.code, text);
		});
	}
}

for (const [name, text, options, message] of [
	['a.unknown', 'x', {}, 'Unsupported file type: a.unknown'],
	['a.ts', 'x', { printWidth: 1000 }, 'Failed to parse configuration: '],
	['a.svelte', '<p></p>', { svelte: false }, 'Cannot format `.svelte`'],
	['a.svelte', '<p>{a +}</p>', {}, 'Unexpected token'],
] as const) {
	test(`format() returns ${name} as it was, and why, when it cannot format it: ${message}`, async () => {
		const result = await format(name, text, options);
		assert.equal(result.code, text);
		const [error, ...more] = result.errors;
		assert.deepEqual(more, []);
		assert.ok(error, 'one error');
		assert.ok(error.message.startsWith(message), error.message);
	});
}
