import assert from 'node:assert/strict';
import { test } from 'node:test';
import { askedAt } from './typed.ts';

test('a typed `>` or `/` is asked about right after it', () => {
	assert.deepEqual(askedAt({ text: '>', rangeLength: 0, line: 2, character: 4 }), {
		line: 2,
		character: 5,
	});
	assert.deepEqual(askedAt({ text: '</', rangeLength: 0, line: 0, character: 0 }), {
		line: 0,
		character: 2,
	});
});

test('other text, or text that replaced some, is not', () => {
	assert.equal(askedAt({ text: 'a', rangeLength: 0, line: 0, character: 0 }), undefined);
	assert.equal(askedAt({ text: '>', rangeLength: 1, line: 0, character: 0 }), undefined);
	assert.equal(askedAt({ text: '', rangeLength: 1, line: 0, character: 0 }), undefined);
});
