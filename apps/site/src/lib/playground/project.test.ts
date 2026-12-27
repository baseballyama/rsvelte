import assert from 'node:assert/strict';
import { test } from 'node:test';
import { nameProblem } from './project.ts';

test('names a file with an extension the playground can run', () => {
	assert.equal(nameProblem('lib/Button.svelte', []), undefined);
	assert.equal(nameProblem('state.svelte.ts', []), undefined);
	for (const name of ['Button', '.svelte', '/a.js', 'a//b.js', '../a.js', 'a b.js'])
		assert.notEqual(nameProblem(name, []), undefined, name);
	assert.match(nameProblem('App.svelte', ['App.svelte']) ?? '', /Another file/);
});
