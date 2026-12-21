// @rsvelte/rsvelte/check: the type check of one document, as `rsvelte typecheck` checks its
// project.
import binding, { directory } from './binding.js';

/**
 * Type checks the project in the current directory with `sourceText` in place of the file
 * `fileName`, and resolves to what `rsvelte typecheck` reports in that file.
 *
 * @param {string} fileName
 * @param {string} sourceText
 * @returns {Promise<import('./check.d.ts').Finding[]>}
 */
export async function check(fileName, sourceText) {
	return JSON.parse(await binding.check(process.cwd(), fileName, sourceText, directory));
}
