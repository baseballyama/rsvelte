import assert from 'node:assert/strict';
import { test } from 'node:test';
import { unseen, type Problem } from './unseen.ts';

const problem = (code: string | number, line: number, source = 'ts'): Problem => ({
	source,
	code,
	range: { start: { line, character: 0 } },
});

test('a type error that another extension shows is left out, whatever its code is written as', () => {
	const given = [problem(2304, 1), problem(2322, 2)];
	assert.deepEqual(unseen(given, [problem('2304', 1)], []), [problem(2322, 2)]);
});

test('what this extension shows itself stays', () => {
	const given = [problem(2304, 1)];
	assert.deepEqual(unseen(given, given, given), given);
});

test('an error comes back once the other extension shows it no more', () => {
	const given = [problem(2304, 1)];
	assert.deepEqual(unseen(given, given, []), []);
	assert.deepEqual(unseen(given, [], []), given);
});

test('a lint problem is always shown', () => {
	const given = [problem('no-undef', 1, 'oxc')];
	assert.deepEqual(unseen(given, given, []), given);
});
