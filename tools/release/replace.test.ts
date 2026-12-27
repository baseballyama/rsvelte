import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';

const CLI = path.resolve(import.meta.dirname, '../../apps/cli');
const skip = process.platform === 'win32' && 'the command starts through Node on Windows';

/** A project that installs @rsvelte/cli, whose program prints how it was started. */
function project(run: (modules: string, native: string) => void) {
	const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'rsvelte-replace-')));
	try {
		const modules = path.join(root, 'node_modules');
		const cli = path.join(modules, '@rsvelte/cli');
		const platform = path.join(modules, '@rsvelte/cli-here');
		for (const directory of ['bin', 'command'])
			fs.mkdirSync(path.join(cli, directory), { recursive: true });
		fs.mkdirSync(platform);
		fs.mkdirSync(path.join(modules, '.bin'));
		fs.writeFileSync(path.join(cli, 'package.json'), '{ "type": "module" }');
		fs.writeFileSync(path.join(cli, 'command/package.json'), '{ "type": "commonjs" }');
		fs.copyFileSync(path.join(CLI, 'command'), path.join(cli, 'command/rsvelte'));
		fs.copyFileSync(path.join(CLI, 'launcher.js'), path.join(cli, 'bin/rsvelte.js'));
		for (const file of ['program.js', 'replace.js'])
			fs.copyFileSync(path.join(CLI, file), path.join(cli, 'bin', file));
		fs.writeFileSync(
			path.join(cli, 'platforms.json'),
			JSON.stringify({ [`${process.platform}-${process.arch}`]: '@rsvelte/cli-here' }),
		);
		const native = path.join(platform, 'rsvelte');
		fs.writeFileSync(native, '#!/bin/sh\necho "native $1 [$NODE_PATH]"\nexit 3\n', { mode: 0o755 });
		run(modules, native);
	} finally {
		fs.rmSync(root, { recursive: true, force: true });
	}
}

/** What the project's command prints, with this Node on the PATH or with none. */
function start(modules: string, node: boolean, nodePath?: string) {
	const run = spawnSync(path.join(modules, '.bin/rsvelte'), ['a b'], {
		cwd: path.dirname(modules),
		encoding: 'utf8',
		env: {
			PATH: node ? `${path.dirname(process.execPath)}:/usr/bin:/bin` : '/usr/bin:/bin',
			...(nodePath ? { NODE_PATH: nodePath } : {}),
		},
	});
	return { output: run.stdout.trim(), status: run.status, error: run.stderr };
}

const link = (modules: string) =>
	fs.symlinkSync('../@rsvelte/cli/command/rsvelte', path.join(modules, '.bin/rsvelte'));

test(
	'a command that npm links starts the program without Node after its first run',
	{ skip },
	() => {
		project((modules) => {
			link(modules);
			const expected = { output: 'native a b []', status: 3, error: '' };
			assert.deepEqual(start(modules, true), expected);
			assert.deepEqual(start(modules, false), expected);
			assert.deepEqual(fs.readdirSync(path.join(modules, '@rsvelte/cli/command')).toSorted(), [
				'package.json',
				'rsvelte',
			]);
		});
	},
);

/** How pnpm 11 and pnpm 12 name a path below their script's directory. */
const PNPM = {
	11: { from: (file: string) => `"$basedir/${file}"`, hoisted: '"/hoisted"' },
	12: {
		from: (file: string) => `"$basedir_abs"/'${file}'`,
		hoisted: `"$basedir_abs"/'../hoisted'`,
	},
};
for (const [version, { from, hoisted }] of Object.entries(PNPM)) {
	test(
		`the script pnpm ${version} writes starts the program and keeps its NODE_PATH`,
		{ skip },
		() => {
			project((modules, native) => {
				const entry = path.join(modules, '.bin/rsvelte');
				const script = `#!/bin/sh
basedir=$(dirname "$0")
basedir_abs=$(cd "$basedir" && pwd -P)
if [ -z "$NODE_PATH" ]; then
  export NODE_PATH=${hoisted}
else
  export NODE_PATH=${hoisted}:"$NODE_PATH"
fi
if [ -x "$basedir/node" ]; then
  exec "$basedir/node"  "$basedir/../@rsvelte/cli/command/rsvelte" "$@"
else
  exec node  ${from('../@rsvelte/cli/command/rsvelte')} "$@"
fi
`;
				fs.writeFileSync(entry, script, { mode: 0o755 });
				const passed = version === '11' ? '/hoisted' : `${modules}/.bin/../hoisted`;
				const expected = { output: `native a b [${passed}]`, status: 3, error: '' };
				assert.deepEqual(start(modules, true), expected);
				assert.deepEqual(start(modules, false), expected);
				assert.equal(start(modules, false, '/own').output, `native a b [${passed}:/own]`);
				// pnpm's own lines stay, for a project whose program is gone.
				const changed = fs.readFileSync(entry, 'utf8');
				fs.renameSync(native, `${native}.moved`);
				assert.match(start(modules, true).error, /is not installed/);
				assert.equal(fs.readFileSync(entry, 'utf8'), changed);
			});
		},
	);
}

test('the command stays where Yarn runs Node on it, and where nothing can write', { skip }, () => {
	project((modules) => {
		link(modules);
		const command = path.join(modules, '@rsvelte/cli/command');
		const same = () => {
			assert.equal(start(modules, true).output, 'native a b []');
			assert.ok(!fs.lstatSync(path.join(command, 'rsvelte')).isSymbolicLink());
		};
		fs.writeFileSync(path.join(modules, '.yarn-state.yml'), '');
		same();
		fs.rmSync(path.join(modules, '.yarn-state.yml'));
		// The root user of a container writes to any directory.
		if (process.getuid?.() === 0) return;
		fs.chmodSync(command, 0o555);
		same();
		fs.chmodSync(command, 0o755);
	});
});
