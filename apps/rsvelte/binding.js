// Loads the native addon: the file `RSVELTE_BINDING` names, which the tests build, or else the
// platform package npm installed for this machine, which the release names in platforms.json.
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname } from 'node:path';

import { packageFile } from './package-file.js';

const require = createRequire(import.meta.url);
const path = process.env.RSVELTE_BINDING ?? `${platformPackage()}/rsvelte.node`;

function platformPackage() {
	const platform = `${process.platform}-${process.arch}`;
	/** @type {Record<string, string>} */
	const platforms = JSON.parse(readFileSync(packageFile('platforms.json'), 'utf8'));
	const name = platforms[platform];
	if (!name) throw new Error(`rsvelte: there is no addon for ${platform}`);
	return name;
}
/**
 * @typedef {import('./compiler-api.js').Compiler & {
 *   run(argv: string[], programs: string): number,
 *   format(fileName: string, sourceText: string, options: string): import('./format.d.ts').FormatResult,
 *   check(directory: string, fileName: string, sourceText: string, programs: string): Promise<string>,
 *   lint(fileName: string, sourceText: string, configuration: string): Promise<string>,
 * }} Binding
 */

/** @type {{ exports: Binding }} */
const module = { exports: /** @type {any} */ ({}) };
let file;
try {
	file = process.env.RSVELTE_BINDING ? path : require.resolve(path);
	process.dlopen(module, file);
} catch (error) {
	throw new Error(
		`rsvelte: cannot load ${path}: install rsvelte again, with optional dependencies`,
		{
			cause: error,
		},
	);
}

export default module.exports;

/** The directory of the addon, where a release installs the programs it starts too. */
export const directory = dirname(file);
