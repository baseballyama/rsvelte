import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mergeProblems, readCompile, readPipeline, restoreLines } from './problems.ts';

const finding = {
	rule: 'no-unused-vars',
	message: "'unused' is assigned a value but never used.",
	start: { line: 3, column: 7 },
	end: { line: 3, column: 13 },
};

test('reads lint findings and diagnostics as problems, and other files as files', () => {
	const { files, problems } = readPipeline(
		JSON.stringify({
			ok: true,
			steps: [
				{
					files: [
						{ name: 'lint.json', text: JSON.stringify({ findings: [finding] }) },
						{ name: 'js', text: 'export {}' },
					],
					diagnostics: [
						{
							code: 'parse_error',
							message: 'oops',
							severity: 'error',
							start: { line: 1, column: 2 },
							end: { line: 1, column: 3 },
						},
					],
				},
			],
		}),
	);
	assert.deepEqual([...files], [['js', 'export {}']]);
	assert.deepEqual(problems, [
		{
			start: { line: 1, column: 2 },
			end: { line: 1, column: 3 },
			rule: 'parse_error',
			message: 'oops',
			severity: 'error',
		},
		{ ...finding, severity: 'warning' },
	]);
});

test('counts the columns of a compile error from 1', () => {
	const report = {
		code: 'expected_token',
		message: 'Expected token }',
		start: { line: 2, column: 0, character: 9 },
		end: { line: 2, column: 1, character: 10 },
	};
	const [problem] = readCompile(JSON.stringify({ error: report })).problems;
	assert.deepEqual(problem?.start, { line: 2, column: 1 });
	assert.equal(problem?.severity, 'error');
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
