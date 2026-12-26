// rsvelte/lint in a browser, over the WebAssembly module.
import { lint as linted } from './tools.browser.js';

/**
 * As `lint()` of lint.js, without `jsPlugins`, which need Node.js.
 *
 * @param {string} fileName
 * @param {string} sourceText
 * @param {import('./lint.d.ts').LintConfig} [config]
 * @returns {Promise<import('./lint.d.ts').Diagnostic[]>}
 */
export async function lint(fileName, sourceText, config = {}) {
	return JSON.parse(linted(fileName, sourceText, JSON.stringify(config)));
}
