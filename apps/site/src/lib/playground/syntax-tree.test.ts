import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parse } from '@rsvelte/rsvelte/compiler';
import { fieldsOf, pathTo, titleOf } from './syntax-tree.ts';

const source = `<script>
  let count = $state(1);
</script>

<p class="a">{count + 1}</p>`;
const root = parse(source, { modern: true });

function around(text: string, length = 0) {
	const start = source.indexOf(text);
	return pathTo(root, { start, end: start + length }).map((branch) => titleOf(branch));
}

test('finds the smallest node around the cursor', () => {
	assert.deepEqual(around('count + 1').at(-1), { type: 'Identifier', detail: 'count' });
	assert.deepEqual(around('p class').at(-1), { type: 'RegularElement', detail: 'p' });
	assert.deepEqual(around('$state').at(-1), { type: 'Identifier', detail: '$state' });
});

test('finds the node around everything that is selected', () => {
	assert.equal(around('count + 1', 'count + 1'.length).at(-1)?.type, 'BinaryExpression');
	assert.equal(around('{count', '{count + 1}'.length).at(-1)?.type, 'ExpressionTag');
});

test('goes through the fields that hold no position', () => {
	assert.deepEqual(
		around('{count').map(({ type }) => type),
		['Root', 'Fragment', undefined, 'RegularElement', 'Fragment', undefined, 'ExpressionTag'],
	);
	assert.deepEqual(pathTo(root, { start: source.length + 1, end: source.length + 1 }), []);
});

test('leaves out what the row already says', () => {
	const names = new Set(fieldsOf(root).map(([name]) => name));
	assert.ok(names.has('fragment'));
	assert.ok(!names.has('type') && !names.has('start'));
});
