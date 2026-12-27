import assert from 'node:assert/strict';
import { test } from 'node:test';
import { missing, ships } from './gate.ts';

test('the sources of the programs ship, their tests and docs do not', () => {
	for (const file of [
		'crates/languages/typescript/check/src/kit.rs',
		'crates/languages/typescript/check/Cargo.toml',
		'crates/languages/svelte/typescript_projection/projection.d.ts',
		'apps/cli/command',
		'apps/cli/launcher.js',
		'apps/cli/program.js',
		'apps/cli/replace.js',
		'apps/cli/README.md',
		'apps/rsvelte/eslint-plugin/configs.cjs',
		'apps/rsvelte/eslint-plugin/rules.json',
		'apps/rsvelte/eslint-plugin/README.md',
	])
		assert.equal(ships(file), true, file);
	for (const file of [
		'crates/languages/typescript/check/src/kit/tests.rs',
		'crates/hosts/command_line/tests/cli/project_check.rs',
		'crates/languages/svelte/check/tests/fixtures/a/input.svelte',
		'crates/languages/css/syntax/examples/parse.rs',
		'crates/hosts/README.md',
		'Cargo.lock',
		'tools/release/stage.ts',
		'apps/cli/package.json',
		'apps/cli/CHANGELOG.md',
		'apps/rsvelte/eslint-plugin/index.test.ts',
		'apps/rsvelte/package.json',
		'corpus/svelte/a/input.svelte',
	])
		assert.equal(ships(file), false, file);
});

test('the files @rsvelte/rsvelte publishes ship, its tests and build scripts do not', () => {
	for (const file of ['apps/rsvelte/compiler.js', 'apps/rsvelte/README.md'])
		assert.equal(ships(file), true, file);
	for (const file of [
		'apps/rsvelte/compiler.test.ts',
		'apps/rsvelte/scripts/generate.ts',
		'apps/rsvelte/package.json',
	])
		assert.equal(ships(file), false, file);
});

test('a changeset, even an empty one, lets a change that ships pass', () => {
	const changed = [
		'crates/languages/typescript/check/src/kit.rs',
		'tools/performance/baseline.json',
	];
	assert.deepEqual(missing(changed, []), ['crates/languages/typescript/check/src/kit.rs']);
	assert.deepEqual(missing(changed, ['.changeset/kit.md']), []);
	assert.deepEqual(missing(changed, ['.changeset/README.md']), changed.slice(0, 1));
	assert.deepEqual(missing(['crates/a/src/tests.rs'], []), []);
});
