// rsvelte/check-files: the type check of a project held in memory, by TypeScript as a WebAssembly
// module.
import { tsc } from '@tsrs/wasm';

import init, { FilesCheck } from '#wasm-check';

await init();

/**
 * Type checks a project whose files are `files`, texts by absolute path.
 *
 * @param {Record<string, string>} files
 * @returns {Promise<Record<string, import('./check.d.ts').Finding[]>>}
 */
export async function checkFiles(files) {
	const check = new FilesCheck(JSON.stringify(files));
	const { diagnostics, exitCode, stderr } = await tsc(['-p', check.tsconfig], {
		cwd: '/',
		files: { ...files, ...JSON.parse(check.files) },
		diagnostics: 'json',
	});
	if (!diagnostics) {
		throw new Error(`the type checker stopped with exit code ${exitCode}: ${stderr}`);
	}
	return JSON.parse(check.finish(JSON.stringify(diagnostics)));
}
