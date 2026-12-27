// Writes the npm packages of a release: `@rsvelte/cli` and `@rsvelte/rsvelte`, each with one
// package per platform that holds what the platform's build made, of which npm installs the one
// for the machine.
import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';

const ROOT = path.resolve(import.meta.dirname, '../..');

/** Each platform a release builds, by its Rust target, and the npm package that carries it. */
export const PLATFORMS = [
	{ target: 'aarch64-apple-darwin', os: 'darwin', cpu: 'arm64', suffix: 'darwin-arm64' },
	{ target: 'x86_64-apple-darwin', os: 'darwin', cpu: 'x64', suffix: 'darwin-x64' },
	{ target: 'aarch64-unknown-linux-gnu', os: 'linux', cpu: 'arm64', suffix: 'linux-arm64-gnu' },
	{ target: 'x86_64-unknown-linux-gnu', os: 'linux', cpu: 'x64', suffix: 'linux-x64-gnu' },
	{ target: 'x86_64-pc-windows-msvc', os: 'win32', cpu: 'x64', suffix: 'win32-x64-msvc' },
] as const;

/** The programs each platform package holds: the command, and the content mapper it starts. */
export const PROGRAMS = ['rsvelte', 'rsvelte-content-mapper'] as const;

/** The tsrs releases `rsvelte typecheck` is tested with. */
export const TSRS = '>=7.1.0-beta.tsrs2 <7.2.0';

/** The `@tsrs/wasm` releases `checkFiles()` is tested with. */
const TSRS_WASM = '~7.1.0';

const REPOSITORY = { type: 'git', url: 'git+https://github.com/baseballyama/rsvelte.git' };
const DESCRIPTION = 'Lint, format and type check Svelte and TypeScript, fast';

/** The package people install; npm refuses `rsvelte` as too close to `svelte`. */
export const COMMAND_PACKAGE = '@rsvelte/cli';

/** Turns off in ESLint the rules `rsvelte lint` runs; npm refuses `eslint-plugin-rsvelte` as too close to `eslint-plugin-svelte`. */
export const ESLINT_PLUGIN_PACKAGE = '@rsvelte/eslint-plugin';

const PACKAGE = path.join(ROOT, 'apps/rsvelte');
const ESLINT_PLUGIN = 'eslint-plugin';

/** rsvelte's JavaScript API, and the `rsvelte` command run inside Node.js by the addon. */
export const API_PACKAGE = '@rsvelte/rsvelte';

const API = path.join(ROOT, 'apps/rsvelte');

/** The addon's file, in a build's bindings and in its platform package. */
export const ADDON = 'rsvelte.node';

/** The platform package of the addon, which `apps/rsvelte/binding.js` finds in `platforms.json`. */
export const bindingName = (platform: (typeof PLATFORMS)[number]) =>
	`${API_PACKAGE}-${platform.suffix}`;

/** Where a launcher finds the platform package npm installed for the machine. */
const PLATFORMS_FILE = 'platforms.json';

/** Writes `platforms.json`: each platform's package by `<os>-<cpu>`, as Node.js names the machine. */
function writePlatforms(directory: string, name: (platform: (typeof PLATFORMS)[number]) => string) {
	const platforms = Object.fromEntries(PLATFORMS.map((p) => [`${p.os}-${p.cpu}`, name(p)]));
	fs.writeFileSync(
		path.join(directory, PLATFORMS_FILE),
		`${JSON.stringify(platforms, null, '\t')}\n`,
	);
}

/** Where a build writes the WebAssembly module, in `apps/rsvelte` and in its package. */
const WASM = 'generated/wasm/';

/** What a release's builds made: the programs and the addon by Rust target, and the WebAssembly module. */
export interface Builds {
	programs: string;
	bindings: string;
	wasm: string;
}

export const packageName = (platform: (typeof PLATFORMS)[number]) =>
	`@rsvelte/cli-${platform.suffix}`;

/** The version in `[workspace.package]` of a Cargo.toml. */
export function cargoVersion(manifest: string): string {
	const section = /^\[workspace\.package\]$([\s\S]*?)(?=^\[|$(?![\s\S]))/m.exec(manifest)?.[1];
	const version = section && /^version = "([^"]+)"$/m.exec(section)?.[1];
	if (!version) throw new Error('Cargo.toml has no [workspace.package] version');
	return version;
}

/**
 * Writes every package below `out`, and returns their directories in the order to publish them:
 * each platform package before the package that names it.
 */
export function stage(builds: Builds, out: string, version: string): string[] {
	fs.mkdirSync(out, { recursive: true });
	const license = fs.readFileSync(path.join(ROOT, 'LICENSE'));
	const write = (directory: string, manifest: object) => {
		fs.mkdirSync(directory, { recursive: true });
		fs.writeFileSync(
			path.join(directory, 'package.json'),
			`${JSON.stringify(manifest, null, '\t')}\n`,
		);
		fs.writeFileSync(path.join(directory, 'LICENSE'), license);
	};
	const order: string[] = [];
	const eslintPlugin = path.join(out, ESLINT_PLUGIN);
	// The plugin is the `eslint-plugin` subpath of the package, with the same files in the same
	// directory, so it finds the version in the manifest above it.
	const workspace = JSON.parse(fs.readFileSync(path.join(PACKAGE, 'package.json'), 'utf8'));
	const prefix = `./${ESLINT_PLUGIN}`;
	const exports = Object.fromEntries(
		Object.entries(workspace.exports)
			.filter(([key]) => key === prefix || key.startsWith(`${prefix}/`))
			.map(([key, target]) => [`.${key.slice(prefix.length)}`, target]),
	);
	const pluginFiles = workspace.files.filter((file: string) =>
		file.startsWith(`${ESLINT_PLUGIN}/`),
	);
	write(eslintPlugin, {
		name: ESLINT_PLUGIN_PACKAGE,
		version,
		description: 'Turn off all rules already supported by rsvelte',
		keywords: ['eslint', 'eslintplugin', 'eslint-plugin', 'svelte', 'rsvelte', 'rules'],
		license: 'MIT',
		repository: { ...REPOSITORY, directory: `apps/rsvelte/${ESLINT_PLUGIN}` },
		type: 'module',
		exports,
		files: pluginFiles,
		engines: { node: '>=18.18' },
	});
	for (const file of pluginFiles) {
		fs.mkdirSync(path.dirname(path.join(eslintPlugin, file)), { recursive: true });
		fs.copyFileSync(path.join(PACKAGE, file), path.join(eslintPlugin, file));
	}
	fs.copyFileSync(
		path.join(PACKAGE, ESLINT_PLUGIN, 'README.md'),
		path.join(eslintPlugin, 'README.md'),
	);
	order.push(eslintPlugin);
	for (const platform of PLATFORMS) {
		const directory = path.join(out, `cli-${platform.suffix}`);
		const extension = platform.os === 'win32' ? '.exe' : '';
		const files = PROGRAMS.map((program) => `${program}${extension}`);
		write(directory, {
			name: packageName(platform),
			version,
			description: `The ${platform.suffix} build of rsvelte`,
			license: 'MIT',
			repository: REPOSITORY,
			os: [platform.os],
			cpu: [platform.cpu],
			...(platform.os === 'linux' ? { libc: ['glibc'] } : {}),
			files,
			preferUnplugged: true,
		});
		for (const file of files)
			copyProgram(path.join(builds.programs, platform.target, file), directory);
		order.push(directory);
	}
	const command = path.join(out, 'cli');
	write(command, {
		name: COMMAND_PACKAGE,
		version,
		description: DESCRIPTION,
		keywords: ['svelte', 'lint', 'format', 'typecheck', 'typescript'],
		license: 'MIT',
		repository: REPOSITORY,
		type: 'module',
		bin: { rsvelte: 'command/rsvelte' },
		files: ['bin', 'command', PLATFORMS_FILE, 'CHANGELOG.md'],
		engines: { node: '>=18' },
		optionalDependencies: Object.fromEntries(PLATFORMS.map((p) => [packageName(p), version])),
		peerDependencies: { tsrs: TSRS },
		peerDependenciesMeta: { tsrs: { optional: true } },
	});
	fs.mkdirSync(path.join(command, 'bin'), { recursive: true });
	const cli = path.join(ROOT, 'apps/cli');
	fs.copyFileSync(path.join(cli, 'launcher.js'), path.join(command, 'bin/rsvelte.js'));
	fs.copyFileSync(path.join(cli, 'program.js'), path.join(command, 'bin/program.js'));
	fs.copyFileSync(path.join(cli, 'replace.js'), path.join(command, 'bin/replace.js'));
	// A file without an extension runs as CommonJS on every Node the package supports.
	fs.mkdirSync(path.join(command, 'command'));
	fs.writeFileSync(path.join(command, 'command/package.json'), '{ "type": "commonjs" }\n');
	fs.copyFileSync(path.join(cli, 'command'), path.join(command, 'command/rsvelte'));
	fs.chmodSync(path.join(command, 'command/rsvelte'), 0o755);
	fs.copyFileSync(path.join(cli, 'README.md'), path.join(command, 'README.md'));
	fs.copyFileSync(path.join(cli, 'CHANGELOG.md'), path.join(command, 'CHANGELOG.md'));
	writePlatforms(command, packageName);
	order.push(command);
	order.push(...stageApi(builds, out, version, write));
	return order;
}

/** Copies a program a build made into `directory`, executable, since an artifact loses the bit. */
function copyProgram(built: string, directory: string) {
	if (!fs.existsSync(built)) throw new Error(`${built} is missing`);
	const file = path.join(directory, path.basename(built));
	fs.copyFileSync(built, file);
	fs.chmodSync(file, 0o755);
}

/** The addon's platform packages and `@rsvelte/rsvelte`, in the order to publish them. */
function stageApi(
	builds: Builds,
	out: string,
	version: string,
	write: (directory: string, manifest: object) => void,
): string[] {
	const order: string[] = [];
	for (const platform of PLATFORMS) {
		const directory = path.join(out, `rsvelte-${platform.suffix}`);
		// The addon starts the content mapper from its own directory.
		const mapper = `rsvelte-content-mapper${platform.os === 'win32' ? '.exe' : ''}`;
		write(directory, {
			name: bindingName(platform),
			version,
			description: `The ${platform.suffix} addon of ${API_PACKAGE}`,
			license: 'MIT',
			repository: REPOSITORY,
			os: [platform.os],
			cpu: [platform.cpu],
			...(platform.os === 'linux' ? { libc: ['glibc'] } : {}),
			files: [ADDON, mapper],
		});
		const addon = path.join(builds.bindings, platform.target, ADDON);
		if (!fs.existsSync(addon)) throw new Error(`${addon} is missing`);
		fs.copyFileSync(addon, path.join(directory, ADDON));
		copyProgram(path.join(builds.programs, platform.target, mapper), directory);
		order.push(directory);
	}
	const directory = path.join(out, 'rsvelte');
	// The workspace manifest names what ships; its development dependencies are the tests'.
	const workspace = JSON.parse(fs.readFileSync(path.join(API, 'package.json'), 'utf8'));
	const changelog = fs.existsSync(path.join(API, 'CHANGELOG.md')) ? ['CHANGELOG.md'] : [];
	write(directory, {
		name: API_PACKAGE,
		version,
		description: workspace.description,
		keywords: ['svelte', 'compiler', 'lint', 'format', 'typecheck'],
		license: 'MIT',
		repository: { ...REPOSITORY, directory: 'apps/rsvelte' },
		type: workspace.type,
		bin: workspace.bin,
		imports: workspace.imports,
		exports: workspace.exports,
		files: [...workspace.files, PLATFORMS_FILE, ...changelog],
		engines: workspace.engines,
		dependencies: workspace.dependencies,
		optionalDependencies: Object.fromEntries(PLATFORMS.map((p) => [bindingName(p), version])),
		peerDependencies: { ...workspace.peerDependencies, '@tsrs/wasm': TSRS_WASM, tsrs: TSRS },
		peerDependenciesMeta: { '@tsrs/wasm': { optional: true }, tsrs: { optional: true } },
	});
	for (const file of [...workspace.files, ...changelog, 'README.md']) {
		const source = file.startsWith(WASM)
			? path.join(builds.wasm, file.slice(WASM.length))
			: path.join(API, file);
		if (!fs.existsSync(source)) throw new Error(`${source} is missing`);
		fs.mkdirSync(path.dirname(path.join(directory, file)), { recursive: true });
		fs.copyFileSync(source, path.join(directory, file));
	}
	writePlatforms(directory, bindingName);
	fs.chmodSync(path.join(directory, workspace.bin.rsvelte), 0o755);
	order.push(directory);
	return order;
}

export async function main(args: string[]): Promise<void> {
	const { values } = parseArgs({
		args,
		options: {
			programs: { type: 'string' },
			bindings: { type: 'string' },
			wasm: { type: 'string' },
			out: { type: 'string' },
		},
	});
	const { programs, bindings, wasm, out } = values;
	if (!programs || !bindings || !wasm || !out)
		throw new Error('stage needs --programs, --bindings, --wasm and --out');
	const version = cargoVersion(fs.readFileSync(path.join(ROOT, 'Cargo.toml'), 'utf8'));
	// The addon and the command report the Cargo version, so both packages carry it.
	for (const manifest of ['apps/cli/package.json', 'apps/rsvelte/package.json']) {
		const versioned = JSON.parse(fs.readFileSync(path.join(ROOT, manifest), 'utf8'));
		if (versioned.version !== version)
			throw new Error(
				`${manifest} is ${versioned.version} but Cargo.toml is ${version}; run node tools/release/release.ts version`,
			);
	}
	for (const directory of stage({ programs, bindings, wasm }, out, version)) console.log(directory);
}
