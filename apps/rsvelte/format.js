// @rsvelte/rsvelte/format: oxfmt's `format()`, with Svelte files formatted natively where oxfmt
// would call Prettier.
import binding from './binding.js';

/**
 * Formats `sourceText` as the file `fileName`, as oxfmt's `format()` does: `options` is oxfmt's
 * configuration, and no configuration or ignore file is read.
 *
 * @param {string} fileName
 * @param {string} sourceText
 * @param {import('./format.d.ts').FormatOptions} [options]
 * @returns {Promise<import('./format.d.ts').FormatResult>}
 */
export async function format(fileName, sourceText, options = {}) {
	return binding.format(fileName, sourceText, JSON.stringify(options));
}
