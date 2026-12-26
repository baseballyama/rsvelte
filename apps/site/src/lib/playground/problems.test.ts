import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mergeProblems, readCompile, readLint, restoreLines } from './problems.ts';

const finding = {
	rule: 'no-unused-vars',
	message: "'unused' is assigned a value but never used.",
	start: { line: 3, column: 7 },
	end: { line: 3, column: 13 },
};

const diagnostic = (code: string, offset: number, length: number) => ({
	message: 'oops',
	code,
	severity: 'warning' as const,
	filename: 'App.svelte',
	labels: [{ span: { offset, length, line: null, column: null } }],
});

test('places a lint finding by its byte offsets, and names its rule as a configuration does', () => {
	const problems = readLint(
		[diagnostic('eslint(no-unused-vars)', 10, 1), diagnostic('svelte(button-has-type)', 4, 3)],
		'<a>\nあ x\ny',
	);
	assert.deepEqual(
		problems.map(({ rule, start, end }) => ({ rule, start, end })),
		[
			{ rule: 'no-unused-vars', start: { line: 3, column: 1 }, end: { line: 3, column: 2 } },
			{
				rule: 'svelte/button-has-type',
				start: { line: 2, column: 1 },
				end: { line: 2, column: 2 },
			},
		],
	);
});

test('counts the columns of a compile error from 1', () => {
	const report = {
		code: 'expected_token',
		start: { line: 2, column: 0, character: 9 },
		end: { line: 2, column: 1, character: 10 },
	};
	const [problem] = readCompile(() => {
		throw Object.assign(new Error('Expected token }'), report);
	}).problems;
	assert.deepEqual(problem?.start, { line: 2, column: 1 });
	assert.equal(problem?.severity, 'error');
});

test('passes on an error that is no report about the source', () => {
	assert.throws(() =>
		readCompile(() => {
			throw new WebAssembly.RuntimeError('unreachable');
		}),
	);
});

test('merges what two tools both report, in source order', () => {
	const later = { ...finding, severity: 'warning' as const };
	const earlier = { ...later, start: { line: 1, column: 1 } };
	assert.deepEqual(mergeProblems([later, earlier, { ...later, rule: 'other' }]), [earlier, later]);
});

test('finds the line of a problem again after its types were removed', () => {
	const source = 'type A = 1;\nclass B {\n\t$effect(1);\n}\n';
	const at = { line: 2, column: 3 };
	const problem = {
		...finding,
		start: at,
		end: { line: 2, column: 5 },
		severity: 'error' as const,
	};
	const [found] = restoreLines([problem], 'class B {\n  $effect(1);\n}\n', source);
	assert.deepEqual(
		[found?.start, found?.end],
		[
			{ line: 3, column: 2 },
			{ line: 3, column: 4 },
		],
	);
	const [lost] = restoreLines([problem], 'x\n  y\n', source);
	assert.deepEqual(lost?.start, { line: 1, column: 1 });
});
