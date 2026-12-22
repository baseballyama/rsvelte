import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { cells, OUT } from './format-boundary.ts';

test('the committed cells are the generated ones', () => {
	const made = cells(new Map());
	assert.ok(made.size > 1000);
	const committed = fs
		.readdirSync(OUT, { recursive: true, encoding: 'utf8' })
		.filter((file) => file.endsWith('.svelte') && !file.startsWith('test262'));
	assert.deepEqual(committed.toSorted(), [...made.keys()].toSorted());
	for (const [file, text] of made) {
		assert.equal(fs.readFileSync(path.join(OUT, file), 'utf8'), text, file);
	}
});
