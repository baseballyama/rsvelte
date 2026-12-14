/** A position, with the line and the UTF-16 column counted from 0. */
export interface Position {
	line: number;
	character: number;
}

/** An error, as svelte-check's `--output machine-verbose` reports one. */
export interface Finding {
	/** TypeScript's error code, or -1 for a component that does not parse. */
	code: number;
	message: string;
	start: Position;
	end: Position;
}

/**
 * Type checks the project in the current directory with `sourceText` in place of the file
 * `fileName`, and resolves to that file's findings: the errors `rsvelte typecheck` reports for it,
 * without the Svelte compiler's warnings.
 *
 * It checks the whole project, with the type checker in the project's `node_modules`. It rejects
 * when the project's `tsconfig.json` does not select the file, when the configuration has an
 * error, and when the file cannot be checked.
 */
export function check(fileName: string, sourceText: string): Promise<Finding[]>;
