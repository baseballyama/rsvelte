import assert from 'node:assert/strict';
import { test } from 'node:test';
import { decodeProject, encodeProject } from './share.ts';

test('a link keeps the names, the order and the text of the files', async () => {
	const files = [
		{ name: 'App.svelte', text: '<p>日本語 🦀</p>\n' },
		{ name: 'lib/a.ts', text: '' },
	];
	const encoded = await encodeProject(files);
	assert.match(encoded, /^[\w-]+$/);
	assert.deepEqual(await decodeProject(encoded), files);
});

test('a damaged link or one without an entry opens nothing', async () => {
	assert.equal(await decodeProject('not a project'), undefined);
	assert.equal(await decodeProject(await encodeProject([{ name: 'a.js', text: '' }])), undefined);
});
