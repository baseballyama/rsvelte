// rsvelte/format in a browser, over the WebAssembly module.
import { format as formatted } from './tools.browser.js';

/**
 * As `format()` of format.js, without `sortTailwindcss`, which needs Node.js.
 *
 * @param {string} fileName
 * @param {string} sourceText
 * @param {import('./format.d.ts').FormatOptions} [options]
 * @returns {Promise<import('./format.d.ts').FormatResult>}
 */
export async function format(fileName, sourceText, options = {}) {
	return JSON.parse(formatted(fileName, sourceText, JSON.stringify(options)));
}
