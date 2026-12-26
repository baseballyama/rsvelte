// Bundles the JavaScript side of oxlint's JS plugins, from the fork revision rsvelte is pinned to,
// into the file `rsvelte lint` embeds. The fork's trees have their own memory layout, which this
// code reads, so the code of the `oxlint` package on npm does not fit them.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { build, type Plugin } from 'esbuild';
import { pinnedRevision } from './rebase.ts';

const ROOT = path.resolve(import.meta.dirname, '../..');
const BUNDLE = path.join(ROOT, 'crates/hosts/command_line/vendor/oxlint-js-plugins.js');

/** What `crates/hosts/command_line/src/release/host_lint/javascript_plugins/server.js` calls. */
const ENTRY = `
export { lintFile, setupRuleConfigs } from './plugins/index.ts';
export { registerPlugin } from './plugins/load.ts';
export { getErrorMessage } from './utils/utils.ts';
export { createWorkspace } from './workspace/index.ts';
export { BUFFER_SIZE } from './generated/constants.ts';
`;

/** The directory of the oxlint crate, in the checkout cargo made of the pinned revision. */
function oxlintDirectory(): string {
	const metadata = JSON.parse(
		execFileSync('cargo', ['metadata', '--format-version', '1', '--locked'], {
			cwd: ROOT,
			encoding: 'utf8',
			maxBuffer: 1 << 28,
		}),
	) as { packages: { name: string; manifest_path: string }[] };
	const oxlint = metadata.packages.find((crate) => crate.name === 'oxlint');
	if (!oxlint) throw new Error('cargo metadata names no oxlint crate');
	return path.dirname(oxlint.manifest_path);
}

/** The directory of the npm package `name`, installed for this tool. */
function packageDirectory(name: string, from = path.join(import.meta.dirname, 'package.json')) {
	for (const directory of createRequire(from).resolve.paths(name) ?? []) {
		const found = path.join(directory, name);
		if (existsSync(path.join(found, 'package.json'))) return found;
	}
	throw new Error(`${name} is not installed; run pnpm install`);
}

/** The npm package that holds `file`: its name, and its directory. */
function packageOf(file: string): { name: string; directory: string } | undefined {
	const [, before, name] = /^(.*\/node_modules\/)((?:@[^/]+\/)?[^/]+)\//.exec(file) ?? [];
	return before && name ? { name, directory: path.join(before, name) } : undefined;
}

/**
 * Finds npm packages where this tool has them: the checkout has no `node_modules`, which oxlint
 * also names by path to import the parts of ESLint that ESLint does not export.
 */
const packages: Plugin = {
	name: 'packages',
	setup({ onLoad, onResolve }) {
		// oxlint imports names from JSON files, which esbuild refuses beside `with { type: 'json' }`.
		onLoad({ filter: /\.json$/ }, ({ path: file }) => ({
			contents: `module.exports = ${readFileSync(file, 'utf8')}`,
			loader: 'js',
		}));
		onResolve({ filter: /\/node_modules\// }, ({ path: file }) => {
			const [, name, rest] = /\/node_modules\/((?:@[^/]+\/)?[^/]+)\/(.*)$/.exec(file)!;
			return { path: path.join(packageDirectory(name!), rest!) };
		});
	},
};

/** The license of each package in the bundle, which the licenses ask a copy to carry. */
function licenses(names: Map<string, string>, oxc: string): string {
	const texts = [...names]
		.toSorted(([a], [b]) => (a < b ? -1 : 1))
		.map(([name, directory]) => {
			const { version } = JSON.parse(readFileSync(path.join(directory, 'package.json'), 'utf8'));
			const file = readdirSync(directory).find((entry) => /^license/i.test(entry));
			if (!file) throw new Error(`${name} has no license file`);
			return [`${name} ${version}`, readFileSync(path.join(directory, file), 'utf8')];
		});
	return [['oxc', readFileSync(path.join(oxc, 'LICENSE'), 'utf8')], ...texts]
		.map(([name, text]) => `${name}\n\n${text!.replaceAll('\r\n', '\n').trim()}`)
		.join('\n\n---\n\n')
		.replaceAll('*/', '* /');
}

/** The bundle of the pinned revision. */
export async function bundle(): Promise<string> {
	const oxlint = oxlintDirectory();
	const result = await build({
		stdin: { contents: ENTRY, resolveDir: path.join(oxlint, 'src-js'), sourcefile: 'entry.ts' },
		absWorkingDir: oxlint,
		bundle: true,
		write: false,
		metafile: true,
		platform: 'node',
		format: 'cjs',
		target: 'node20',
		charset: 'ascii',
		legalComments: 'none',
		logLevel: 'error',
		tsconfigRaw: {},
		// Unminified names would put this machine's paths in the bundle.
		minify: true,
		keepNames: true,
		nodePaths: [path.join(import.meta.dirname, 'node_modules')],
		plugins: [packages],
		// What oxlint's own release build defines.
		define: { DEBUG: 'false', CONFORMANCE: 'false' },
	});
	const names = new Map<string, string>();
	for (const input of Object.keys(result.metafile.inputs)) {
		const found = packageOf(path.resolve(oxlint, input));
		if (found) names.set(found.name, found.directory);
	}
	const revision = pinnedRevision(readFileSync(path.join(ROOT, 'Cargo.toml'), 'utf8'));
	return [
		`// oxlint's JS plugins, from https://github.com/baseballyama/oxc/tree/${revision}/apps/oxlint/src-js`,
		'// Written by `node tools/oxc-fork/oxc-fork.ts js-plugins`; do not edit.',
		`/*\n${licenses(names, path.resolve(oxlint, '../..'))}\n*/`,
		result.outputFiles[0]!.text,
	].join('\n');
}

export async function main(args: string[]): Promise<void> {
	const { values } = parseArgs({
		args,
		options: { check: { type: 'boolean', default: false } },
	});
	const written = await bundle();
	if (!values.check) {
		writeFileSync(BUNDLE, written);
		return;
	}
	if (!existsSync(BUNDLE) || readFileSync(BUNDLE, 'utf8') !== written) {
		console.error(
			`${path.relative(ROOT, BUNDLE)} is not the pinned oxc revision's; run node tools/oxc-fork/oxc-fork.ts js-plugins`,
		);
		process.exitCode = 1;
	}
}
