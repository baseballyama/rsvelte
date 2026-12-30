// Compiles and parses every component below a directory through the addon `RSVELTE_BINDING` names,
// for `pgo.ts` to profile. It loads the addon itself, because the package's compiler.js needs
// dependencies that the release's install leaves out.
//
//   RSVELTE_BINDING=<addon> node tools/release/compile-training.ts <directory>
import fs from 'node:fs';
import path from 'node:path';

interface Addon {
	// The outputs, or the report of an error alone.
	compile(
		source: string,
		filename: string,
		rootDir: string | undefined,
		generate: string,
		dev: boolean,
	): string[];
	// The parts of the tree's transfer that say which object keys it holds, or an error's report.
	parse(
		source: string,
		loose: boolean,
		epoch: number,
		known: number,
	): { epoch: number; first: number; keys: string } | { error: string };
}

const directory = process.argv[2]!;
const loaded = { exports: {} as Addon };
process.dlopen(loaded, process.env.RSVELTE_BINDING!);

let compiled = 0;
let parsed = 0;
// The keys of earlier trees, which the package holds too, so that a tree leaves them out.
let epoch = 0;
let known = 0;
for (const name of fs.globSync('**/*.svelte', { cwd: directory })) {
	const file = path.join(directory, name);
	// A unit's own directory can end in .svelte too.
	if (!fs.statSync(file).isFile()) continue;
	const source = fs.readFileSync(file, 'utf8');
	for (const generate of ['client', 'server'])
		for (const dev of [false, true])
			if (loaded.exports.compile(source, name, undefined, generate, dev).length > 1) compiled++;
	const tree = loaded.exports.parse(source, false, epoch, known);
	if ('error' in tree) continue;
	({ epoch } = tree);
	known = tree.first + JSON.parse(tree.keys).length;
	parsed++;
}
if (compiled === 0) throw new Error(`no component below ${directory} compiles`);
if (parsed === 0) throw new Error(`no component below ${directory} parses`);
