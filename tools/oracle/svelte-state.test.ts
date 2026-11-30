import assert from 'node:assert/strict';
import test from 'node:test';
import { compile } from 'svelte/compiler';
import { resetSvelteState } from './svelte-state.ts';

test('a unit after one with a bidirectional control character still gets its warning', () => {
	const src = '<b>{"a‮b"}</b>';
	const codes = () => compile(src, { generate: false }).warnings.map((w) => w.code);
	assert.deepEqual(codes(), ['bidirectional_control_characters']);
	resetSvelteState();
	assert.deepEqual(codes(), ['bidirectional_control_characters']);
});
