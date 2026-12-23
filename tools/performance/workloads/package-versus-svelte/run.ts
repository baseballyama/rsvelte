// Times `compile` and `parse` of `@rsvelte/rsvelte/compiler` over the native addon and over the
// WebAssembly module against `svelte/compiler`, in one Node.js process, on components of the
// corpus. See README.md.
//
//   node tools/performance/workloads/package-versus-svelte/run.ts --addon <file> [--every 10] [--rounds 7]
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

import { readPack } from '../../../oracle/pack.ts';

const { values } = parseArgs({
	options: {
		addon: { type: 'string' },
		every: { type: 'string', default: '10' },
		rounds: { type: 'string', default: '7' },
	},
});
if (!values.addon)
	throw new Error('--addon names the built addon (cargo build --release -p rsvelte_node)');
const every = Number(values.every);
const rounds = Number(values.rounds);

const root = path.resolve(import.meta.dirname, '../../../..');
const pkg = path.join(root, 'apps/rsvelte');
const wasmFile = path.join(pkg, 'generated/wasm/rsvelte_bg.wasm');
if (!fs.existsSync(wasmFile))
	throw new Error('build the module first: node apps/rsvelte/scripts/generate.ts');
process.env.RSVELTE_BINDING = path.resolve(values.addon);

type Compiled = { js: { code: string } };
interface Api {
	VERSION: string;
	compile(source: string, options: object): Compiled;
	parse(source: string, options: object): unknown;
}
const load = async <T>(file: string): Promise<T> => (await import(pathToFileURL(file).href)) as T;

// What `import 'svelte/compiler'` gives an app: the ESM source, not the bundle `require` gives.
const require = createRequire(path.join(pkg, 'package.json'));
const sveltePackage = require.resolve('svelte/package.json');
const compilerExport = JSON.parse(fs.readFileSync(sveltePackage, 'utf8')).exports['./compiler'];
const svelte = await load<Api>(path.join(path.dirname(sveltePackage), compilerExport.default));

const { compiler } = await load<{ compiler(binding: unknown, installed: string): Api }>(
	path.join(pkg, 'compiler-api.js'),
);
const { wasmBinding } = await load<{ wasmBinding(module: unknown): unknown }>(
	path.join(pkg, 'wasm-binding.js'),
);
const addon = (await load<{ default: unknown }>(path.join(pkg, 'binding.js'))).default;
const wasm = await load<{ initSync(options: { module: Buffer }): void }>(
	path.join(pkg, 'generated/wasm/rsvelte.js'),
);
wasm.initSync({ module: fs.readFileSync(wasmFile) });

const arms: [string, Api][] = [
	['svelte', svelte],
	['addon', compiler(addon, svelte.VERSION)],
	['WebAssembly', compiler(wasmBinding(wasm), svelte.VERSION)],
];

const tasks = {
	compile: (api: Api, source: string) => api.compile(source, { filename: 'App.svelte' }),
	parse: (api: Api, source: string) => api.parse(source, { modern: true }),
};

// Every `every`-th component of every source, that each arm compiles and parses.
let seen = 0;
const sources: string[] = [];
for (const dir of fs.readdirSync(path.join(root, 'corpus/svelte')).toSorted()) {
	const pack = path.join(root, 'corpus/svelte', dir, 'inputs.pack');
	if (!fs.existsSync(pack)) continue;
	for (const entry of readPack(pack)) {
		if (!entry.path.endsWith('.svelte') || ++seen % every !== 0) continue;
		try {
			for (const [, api] of arms) for (const run of Object.values(tasks)) run(api, entry.body);
			sources.push(entry.body);
		} catch {
			// An arm rejects it.
		}
	}
}

/** Each arm's median time of `task`; the arms take turns each round, so a load that changes over the run falls on every arm. */
const medians = (task: (api: Api, source: string) => unknown) => {
	const times: number[][] = arms.map(() => []);
	for (let round = 0; round <= rounds; round++) {
		for (const [index, [, api]] of arms.entries()) {
			const start = performance.now();
			for (const source of sources) task(api, source);
			// The first round warms the code up.
			if (round > 0) times[index]!.push(performance.now() - start);
		}
	}
	return times.map((arm) => arm.toSorted((a, b) => a - b)[arm.length >> 1]!);
};

const tree = execFileSync('git', ['rev-parse', 'HEAD'], { cwd: root, encoding: 'utf8' }).trim();
const bytes = sources.reduce((sum, source) => sum + Buffer.byteLength(source), 0);
console.log(`tree ${tree}, svelte ${svelte.VERSION}, node ${process.version}`);
console.log(`${sources.length} of ${seen} components (every ${every}th), ${bytes} bytes`);
console.log(`median of ${rounds} rounds, in milliseconds\n`);
console.log(['task', ...arms.map(([name]) => name)].join('\t'));
for (const [name, task] of Object.entries(tasks)) {
	console.log([name, ...medians(task).map((time) => time.toFixed(1))].join('\t'));
}
