import assert from 'node:assert/strict';
import { test } from 'node:test';

import { cargoInvocation, missingProfiles, run, withoutMissingProfiles } from './pgo.ts';

test('the instrumented and the optimized build differ only in RUSTFLAGS', () => {
	const environment = {
		PATH: '/bin',
		CARGO_TERM_COLOR: 'always',
		RUSTFLAGS: '-Ctarget-cpu=native',
	};
	for (const which of ['programs', 'addon'] as const) {
		const generate = cargoInvocation(
			which,
			'x86_64-unknown-linux-gnu',
			'-Cprofile-generate=raw',
			environment,
		);
		const use = cargoInvocation(
			which,
			'x86_64-unknown-linux-gnu',
			'-Cprofile-use=merged.profdata',
			environment,
		);
		assert.deepEqual(generate.args, use.args);
		assert.deepEqual({ ...generate.env, RUSTFLAGS: '' }, { ...use.env, RUSTFLAGS: '' });
		assert.equal(generate.env.RUSTFLAGS, '-Cprofile-generate=raw');
		assert.equal(use.env.RUSTFLAGS, '-Cprofile-use=merged.profdata');
	}
});

test('the addon builds apart from the programs', () => {
	const { args } = cargoInvocation('addon', 'aarch64-apple-darwin', '', {});
	assert.ok(args.includes('rsvelte_node') && !args.includes('rsvelte_command_line'));
	assert.ok(
		cargoInvocation('programs', 'aarch64-apple-darwin', '', {}).args.includes(
			'rsvelte-content-mapper',
		),
	);
});

const missing = (name: string) =>
	`warning: probe-cgu.0: no profile data available for function ${name} Hash = 1 up to 0 count discarded\n`;

test('a build that missed the profile is counted', () => {
	assert.equal(missingProfiles(`${missing('a')}${missing('b')}Finished\n`), 2);
	assert.equal(missingProfiles('Finished\n'), 0);
});

test('the log leaves out the counted warnings and keeps the others', () => {
	const bold = '\x1b[1m\x1b[33mwarning\x1b[0m';
	const other = `${bold}: unused variable: \`x\`\n --> a.rs:1:1\n\n`;
	const output = [
		'   Compiling a\n',
		`${bold}\x1b[1m: a-cgu.0: no profile data available for function f Hash = 1\x1b[0m\n\n`,
		other,
		`${missing('g')}\n`,
		`${bold}: \`a\` (lib) generated 3 warnings\n`,
		'    Finished\n',
	].join('');
	assert.equal(withoutMissingProfiles(output), `   Compiling a\n${other}    Finished\n`);
});

const exit = (status: number, accepted?: number) =>
	run(process.execPath, ['-e', `process.exit(${status})`], {}, accepted);

test('a command fails on any exit status above the accepted one', () => {
	assert.equal(exit(0), '');
	assert.equal(exit(2, 2), '');
	assert.throws(() => exit(1));
	assert.throws(() => exit(3, 2));
});
