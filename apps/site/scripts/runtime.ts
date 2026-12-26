// Bundles the browser build of the installed `svelte` package for the playground's preview, which
// runs in a sandboxed frame that cannot load modules from the site.

import { globSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { init, parse } from 'es-module-lexer';
import { build } from 'vite';
import { rewriteImports } from '../src/lib/playground/link.ts';
import type { Runtime } from '../src/lib/playground/link.ts';

const require = createRequire(import.meta.url);

/** The entry points of `svelte` that run in a browser, such as `svelte/store`. */
function entryPoints(): string[] {
	const manifest: { exports: Record<string, string | Record<string, string>> } = JSON.parse(
		readFileSync(require.resolve('svelte/package.json'), 'utf8'),
	);
	return Object.entries(manifest.exports)
		.filter(([, target]) => typeof target === 'object' && 'default' in target)
		.map(([key]) => `svelte${key.slice(1)}`)
		.filter((name) => !/^svelte\/(compiler|server|internal|internal\/server)$/.test(name));
}

/** The types of `svelte` for the playground's type check, by the path they have in a project. */
export function svelteDeclarations(): Record<string, string> {
	const root = path.dirname(require.resolve('svelte/package.json'));
	return Object.fromEntries(
		['package.json', ...globSync(['*.d.ts', 'types/index.d.ts'], { cwd: root })].map((file) => [
			`/node_modules/svelte/${file.replaceAll('\\', '/')}`,
			readFileSync(path.join(root, file), 'utf8'),
		]),
	);
}

const address = (file: string) => `svelte-runtime:/${file}`;

export async function bundleRuntime(): Promise<Runtime> {
	await init();
	const names = entryPoints();
	const result = await build({
		configFile: false,
		logLevel: 'warn',
		resolve: { conditions: ['browser', 'development'] },
		define: { 'process.env.NODE_ENV': '"development"' },
		build: {
			write: false,
			minify: true,
			target: 'esnext',
			rolldownOptions: {
				input: Object.fromEntries(names.map((name) => [name.replaceAll('/', '-'), name])),
				preserveEntrySignatures: 'strict',
				output: { format: 'es', entryFileNames: '[name].js', chunkFileNames: 'chunk-[name].js' },
			},
		},
	});
	if (!('output' in result)) throw new Error('Vite did not return one bundle');
	const modules: Runtime['modules'] = {};
	const entries: Runtime['entries'] = {};
	for (const chunk of result.output) {
		if (chunk.type !== 'chunk') throw new Error(`unexpected asset ${chunk.fileName}`);
		modules[address(chunk.fileName)] = rewriteImports(chunk.code, parse(chunk.code)[0], (name) =>
			address(name.replace(/^\.\//, '')),
		);
		if (chunk.isEntry)
			entries[names.find((name) => name.replaceAll('/', '-') === chunk.name)!] = address(
				chunk.fileName,
			);
	}
	return { entries, modules };
}
