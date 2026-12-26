/**
 * oxlint's configuration, as `.oxlintrc.json` writes it: `plugins`, `rules`, `settings` and
 * `overrides`, with the Svelte rules as `svelte/<name>`.
 */
export type LintConfig = Record<string, unknown>;

/** A place a diagnostic points at. */
export interface Label {
	label?: string;
	span: {
		/** In UTF-8 bytes of the source. */
		offset: number;
		length: number;
		/** From 1. */
		line: number | null;
		/** From 1. */
		column: number | null;
	};
}

/** A diagnostic, as `rsvelte lint --format json` prints one. */
export interface Diagnostic {
	message: string;
	/** The plugin and the rule, such as `svelte(no-at-html-tags)`. */
	code?: string;
	severity: 'error' | 'warning' | 'advice';
	url?: string;
	help?: string;
	note?: string;
	filename: string;
	labels: Label[];
}

/**
 * Lints `sourceText` as the file `fileName` with `config`, as `rsvelte lint --format json` lints
 * the file: `config` is an `.oxlintrc.json`, and no configuration or ignore file is read. The
 * paths of its `jsPlugins` start from the current directory, and each call loads them anew. It
 * rejects a configuration that does not parse, names a rule the linter does not know, or names a
 * JS plugin that does not load.
 */
export function lint(
	fileName: string,
	sourceText: string,
	config?: LintConfig,
): Promise<Diagnostic[]>;
