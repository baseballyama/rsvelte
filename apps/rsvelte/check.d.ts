/** A position, with the line and the UTF-16 column counted from 0. */
export interface Position {
	line: number;
	character: number;
}

/** A problem `rsvelte typecheck` reports in a file. */
export interface Finding {
	severity: 'error' | 'warning';
	/**
	 * `TS` and TypeScript's error code, the Svelte compiler's code such as `js_parse_error`, or
	 * `check_rejected` for a file the type checker cannot take.
	 */
	code: string;
	message: string;
	start: Position;
	end: Position;
}

/**
 * Type checks the project in the current directory with `sourceText` in place of the file
 * `fileName`, and resolves to what `rsvelte typecheck` reports in that file: TypeScript's errors
 * and the Svelte compiler's errors and warnings.
 *
 * It checks the whole project, with the type checker in the project's `node_modules`. It rejects
 * when the project's `tsconfig.json` does not select the file, when the configuration has an
 * error, and when the file cannot be checked.
 */
export function check(fileName: string, sourceText: string): Promise<Finding[]>;
