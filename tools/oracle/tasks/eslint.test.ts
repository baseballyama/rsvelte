import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { declaredGlobals, lintCwdProblem } from './eslint.ts';

test('a later entry overrides a global, and "off" removes it', () => {
	assert.deepEqual(
		declaredGlobals([
			{ languageOptions: { globals: { window: 'readonly', document: 'readonly', b: true } } },
			{ rules: {} },
			{ languageOptions: { globals: { document: 'off', a: 'writable' } } },
		]),
		['a', 'b', 'window'],
	);
});

test('a module the linters load from a cwd must not resolve from it', () => {
	const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'lint-cwd-')));
	const [linterCwd, processCwd] = [path.join(root, 'lint'), path.join(root, 'oracle')];
	const before = process.cwd();
	try {
		fs.mkdirSync(linterCwd);
		fs.mkdirSync(processCwd);
		assert.equal(lintCwdProblem([linterCwd], processCwd), `the cwd is not ${processCwd}`);
		process.chdir(processCwd);
		assert.equal(lintCwdProblem([linterCwd], processCwd), undefined);
		fs.mkdirSync(path.join(root, 'node_modules', 'sass'), { recursive: true });
		fs.writeFileSync(path.join(root, 'node_modules', 'sass', 'index.js'), '');
		assert.equal(
			lintCwdProblem([linterCwd], processCwd),
			`sass from ${linterCwd} resolves, which the linters would load`,
		);
	} finally {
		process.chdir(before);
		fs.rmSync(root, { recursive: true });
	}
});
