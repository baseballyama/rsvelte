// @rsvelte/rsvelte/lint: oxlint with the Svelte plugin `rsvelte lint` runs, for one document.
import binding from './binding.js';

/**
 * Lints `sourceText` as the file `fileName` with `config`, as `rsvelte lint --format json` lints
 * the file: `config` is an `.oxlintrc.json`, and no configuration or ignore file is read.
 *
 * @param {string} fileName
 * @param {string} sourceText
 * @param {import('./lint.d.ts').LintConfig} [config]
 * @returns {Promise<import('./lint.d.ts').Diagnostic[]>}
 */
export async function lint(fileName, sourceText, config = {}) {
	return JSON.parse(await binding.lint(fileName, sourceText, JSON.stringify(config)));
}
