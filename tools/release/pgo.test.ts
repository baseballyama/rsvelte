import assert from 'node:assert/strict';
import { test } from 'node:test';

import { cargoInvocation, missingProfiles, run } from './pgo.ts';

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
	assert.deepEqual(args.slice(-3), ['-p', 'rsvelte_node', '--lib']);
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

test('a command fails on any exit status above the accepted one', () => {
	const exit = (status: number, accepted?: number) =>
		run(process.execPath, ['-e', `process.exit(${status})`], {}, accepted);
	assert.equal(exit(0), '');
	assert.equal(exit(2, 2), '');
	assert.throws(() => exit(1));
	assert.throws(() => exit(3, 2));
});
