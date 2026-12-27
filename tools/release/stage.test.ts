import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
import { test } from 'node:test';
import {
	ADDON,
	API_PACKAGE,
	bindingName,
	type Builds,
	cargoVersion,
	COMMAND_PACKAGE,
	ESLINT_PLUGIN_PACKAGE,
	packageName,
	PLATFORMS,
	PROGRAMS,
	stage,
} from './stage.ts';

/** Writes `text` to `file`, with its directory. */
function write(file: string, text: string) {
	fs.mkdirSync(path.dirname(file), { recursive: true });
	fs.writeFileSync(file, text);
}

/** Stand-ins below `root` for what each platform's build makes, every program printing `program`. */
function builds(root: string, program: string): Builds {
	const made = {
		programs: path.join(root, 'programs'),
		bindings: path.join(root, 'bindings'),
		wasm: path.join(root, 'wasm'),
	};
	for (const platform of PLATFORMS) {
		for (const name of PROGRAMS)
			write(
				path.join(
					made.programs,
					platform.target,
					`${name}${platform.os === 'win32' ? '.exe' : ''}`,
				),
				program,
			);
		write(path.join(made.bindings, platform.target, ADDON), 'not an addon');
	}
	for (const name of ['rsvelte', 'rsvelte_check', 'rsvelte_tools'])
		for (const file of [`${name}.js`, `${name}_bg.wasm`]) write(path.join(made.wasm, file), '');
	return made;
}

test('the version is the workspace package version, not a dependency version', () => {
	const manifest = [
		'[workspace]',
		'[workspace.package]',
		'edition = "2024"',
		'version = "1.2.3"',
		'[workspace.dependencies]',
		'serde = { version = "9.9.9" }',
	].join('\n');
	assert.equal(cargoVersion(manifest), '1.2.3');
	assert.throws(() => cargoVersion('[workspace.dependencies]\nversion = "9"\n'));
});

test(
	'the staged rsvelte starts the platform package installed beside it and passes its exit code',
	{
		skip: process.platform === 'win32' && 'the stand-in program is a shell script',
	},
	() => {
		const root = fs.mkdtempSync(path.join(os.tmpdir(), 'rsvelte-stage-'));
		try {
			const order = stage(
				builds(root, '#!/bin/sh\necho "$0 $*"\nexit 3\n'),
				path.join(root, 'out'),
				'1.2.3',
			);
			assert.equal(order.length, 2 * PLATFORMS.length + 3);
			const cli = order.find((d) => path.basename(d) === 'cli')!;
			assert.ok(
				PLATFORMS.every(
					(p) => order.indexOf(path.join(root, 'out', `cli-${p.suffix}`)) < order.indexOf(cli),
				),
				'the command package is published after its platform packages',
			);
			const manifest = JSON.parse(fs.readFileSync(path.join(cli, 'package.json'), 'utf8'));
			assert.deepEqual(
				Object.keys(manifest.optionalDependencies).toSorted(),
				PLATFORMS.map(packageName).toSorted(),
			);
			assert.ok(Object.values(manifest.optionalDependencies).every((v) => v === '1.2.3'));

			// Lay the packages out as npm installs them, with this machine's platform package only.
			const here = PLATFORMS.find((p) => p.os === process.platform && p.cpu === process.arch);
			assert.ok(here, `no platform package for ${process.platform}-${process.arch}`);
			const modules = path.join(root, 'project/node_modules');
			fs.mkdirSync(path.join(modules, '@rsvelte'), { recursive: true });
			fs.cpSync(cli, path.join(modules, COMMAND_PACKAGE), { recursive: true });
			fs.cpSync(
				path.join(root, 'out', `cli-${here.suffix}`),
				path.join(modules, packageName(here)),
				{
					recursive: true,
				},
			);
			const run = spawnSync(
				process.execPath,
				[path.join(modules, COMMAND_PACKAGE, manifest.bin.rsvelte), 'lint', 'a b'],
				{ encoding: 'utf8' },
			);
			assert.equal(run.status, 3, run.stderr);
			assert.equal(
				run.stdout.trim(),
				`${fs.realpathSync(path.join(modules, packageName(here), 'rsvelte'))} lint a b`,
			);
			fs.rmSync(path.join(modules, packageName(here)), { recursive: true });
			const missing = spawnSync(
				process.execPath,
				[path.join(modules, COMMAND_PACKAGE, manifest.bin.rsvelte)],
				{
					encoding: 'utf8',
				},
			);
			assert.equal(missing.status, 1);
			assert.match(missing.stderr, /is not installed/);
		} finally {
			fs.rmSync(root, { recursive: true, force: true });
		}
	},
);

test('the staged @rsvelte/eslint-plugin loads on its own and reports the release version', async () => {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'rsvelte-stage-plugin-'));
	try {
		const order = stage(builds(root, ''), path.join(root, 'out'), '1.2.3');
		const directory = order.find((d) => path.basename(d) === 'eslint-plugin');
		assert.ok(directory, 'the plugin package is staged');
		const manifest = JSON.parse(fs.readFileSync(path.join(directory, 'package.json'), 'utf8'));
		assert.equal(manifest.name, ESLINT_PLUGIN_PACKAGE);
		assert.equal(manifest.private, undefined);
		for (const file of manifest.files)
			assert.ok(fs.existsSync(path.join(directory, file)), `${file} is staged`);
		// Resolve it by name, as a project does, through `import` and through `require`.
		const project = path.join(root, 'project');
		fs.cpSync(directory, path.join(project, 'node_modules', ESLINT_PLUGIN_PACKAGE), {
			recursive: true,
		});
		const require = createRequire(path.join(project, 'index.js'));
		// The exports have one condition, so `require.resolve` finds what `import` would.
		const imported = (specifier: string) => import(pathToFileURL(require.resolve(specifier)).href);
		const { default: plugin } = await imported(ESLINT_PLUGIN_PACKAGE);
		assert.equal(plugin, require(ESLINT_PLUGIN_PACKAGE));
		assert.equal(plugin.meta.version, '1.2.3');
		assert.ok(
			plugin.configs['flat/all'].some(
				(config: { rules: object }) => 'svelte/indent' in config.rules,
			),
		);
		const { svelteRules } = await imported(`${ESLINT_PLUGIN_PACKAGE}/rules-by-scope`);
		assert.ok('svelte/indent' in svelteRules);
		const { styleRules } = require(`${ESLINT_PLUGIN_PACKAGE}/rules-by-category`);
		assert.ok('svelte/indent' in styleRules);
	} finally {
		fs.rmSync(root, { recursive: true, force: true });
	}
});

test('the staged @rsvelte/rsvelte loads the addon package npm installed for the machine', () => {
	const root = fs.mkdtempSync(path.join(os.tmpdir(), 'rsvelte-stage-api-'));
	try {
		const order = stage(builds(root, ''), path.join(root, 'out'), '1.2.3');
		assert.equal(path.basename(order.at(-1)!), 'rsvelte', 'the package is published last');
		const directory = order.at(-1)!;
		const manifest = JSON.parse(fs.readFileSync(path.join(directory, 'package.json'), 'utf8'));
		assert.equal(manifest.name, API_PACKAGE);
		assert.equal(manifest.private, undefined);
		assert.deepEqual(manifest.devDependencies, undefined);
		assert.deepEqual(
			manifest.optionalDependencies,
			Object.fromEntries(PLATFORMS.map((p) => [bindingName(p), '1.2.3'])),
		);
		assert.deepEqual(
			JSON.parse(fs.readFileSync(path.join(directory, 'platforms.json'), 'utf8')),
			Object.fromEntries(PLATFORMS.map((p) => [`${p.os}-${p.cpu}`, bindingName(p)])),
		);
		for (const file of [...manifest.files, 'README.md'])
			assert.ok(fs.existsSync(path.join(directory, file)), `${file} is staged`);
		for (const platform of PLATFORMS) {
			const binding = path.join(root, 'out', `rsvelte-${platform.suffix}`);
			assert.ok(order.indexOf(binding) < order.indexOf(directory), `${binding} is published first`);
			const {
				name,
				os: system,
				cpu,
				files,
			} = JSON.parse(fs.readFileSync(path.join(binding, 'package.json'), 'utf8'));
			assert.deepEqual([name, system, cpu], [bindingName(platform), [platform.os], [platform.cpu]]);
			for (const file of files) assert.ok(fs.existsSync(path.join(binding, file)), file);
		}

		// binding.js finds the machine's addon by name, so loading the stand-in fails in dlopen.
		const here = PLATFORMS.find((p) => p.os === process.platform && p.cpu === process.arch);
		assert.ok(here, `no platform package for ${process.platform}-${process.arch}`);
		const modules = path.join(root, 'project/node_modules');
		fs.cpSync(directory, path.join(modules, API_PACKAGE), { recursive: true });
		const load = () => {
			const run = spawnSync(
				process.execPath,
				[
					'--input-type=module',
					'--eval',
					'import(process.argv[1]).catch((error) => console.log(error.cause.code));',
					pathToFileURL(path.join(modules, API_PACKAGE, 'binding.js')).href,
				],
				{ encoding: 'utf8', env: { ...process.env, RSVELTE_BINDING: undefined } },
			);
			assert.equal(run.status, 0, run.stderr);
			return run.stdout.trim();
		};
		assert.equal(load(), 'MODULE_NOT_FOUND');
		fs.cpSync(
			path.join(root, 'out', `rsvelte-${here.suffix}`),
			path.join(modules, bindingName(here)),
			{ recursive: true },
		);
		assert.equal(load(), 'ERR_DLOPEN_FAILED');
	} finally {
		fs.rmSync(root, { recursive: true, force: true });
	}
});
