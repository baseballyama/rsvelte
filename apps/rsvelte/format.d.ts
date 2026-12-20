/**
 * oxfmt's configuration, as `.oxfmtrc.json` writes it: Prettier's options, such as `printWidth`
 * and `singleQuote`, and oxfmt's own, such as `sortImports` and `svelte`.
 */
export type FormatOptions = Record<string, unknown>;

/** A place an error points at, in UTF-8 bytes of the source. */
export interface ErrorLabel {
	message: string | null;
	start: number;
	end: number;
}

/** An error, as oxc's JavaScript APIs report one. */
export interface OxcError {
	severity: 'Error' | 'Warning' | 'Advice';
	message: string;
	labels: ErrorLabel[];
	helpMessage: string | null;
	codeframe: string | null;
}

export interface FormatResult {
	/** The formatted text, or the text it was given when there are errors. */
	code: string;
	/** Why the text could not be formatted. */
	errors: OxcError[];
}

/**
 * Formats `sourceText` as the file `fileName`, as oxfmt's `format()` does: `options` is oxfmt's
 * configuration, and no configuration or ignore file is read.
 */
export function format(
	fileName: string,
	sourceText: string,
	options?: FormatOptions,
): Promise<FormatResult>;
