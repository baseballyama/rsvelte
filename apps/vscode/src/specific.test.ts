import assert from 'node:assert/strict';
import { test } from 'node:test';
import { type Pair, withoutOutranked } from './specific.ts';

/** The settings `{ hints: { names, types }, list }` with the places of `hints.names`. */
function kept(names: Pair): unknown {
	const none = { unified: undefined, typescript: undefined };
	return withoutOutranked({ hints: { names: 'none', types: false }, list: ['a'] }, (name) =>
		name === 'hints.names' ? names : none,
	);
}
const rest = { hints: { types: false }, list: ['a'] };
const all = { hints: { names: 'none', types: false }, list: ['a'] };

test('a default gives way to a `typescript` setting', () => {
	assert.deepEqual(kept({ unified: {}, typescript: { globalValue: 'all' } }), rest);
});

test('the setting in the more specific place counts', () => {
	const folder = { workspaceFolderValue: 'all' };
	const workspace = { workspaceValue: 'all' };
	assert.deepEqual(kept({ unified: workspace, typescript: folder }), rest);
	assert.deepEqual(kept({ unified: folder, typescript: workspace }), all);
});

test('`js/ts` counts in the same place, and where neither is set', () => {
	const user = { globalValue: 'all' };
	assert.deepEqual(kept({ unified: user, typescript: user }), all);
	assert.deepEqual(kept({ unified: {}, typescript: {} }), all);
});

test('an editor without the section answers `null`, which stays', () => {
	assert.equal(
		withoutOutranked(null, () => assert.fail('nothing to look up')),
		null,
	);
});
