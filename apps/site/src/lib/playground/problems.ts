// What the compiler and the linter report about one file.

import type { Diagnostic } from '@rsvelte/rsvelte/lint';
import type { CompileResult, Warning } from 'svelte/compiler';

/** A 1-based line and column, in UTF-16 code units. */
export type Position = { line: number; column: number };

export type Problem = {
	start: Position;
	end: Position;
	rule: string | null;
	message: string;
	severity: 'error' | 'warning';
};

/** The place of the UTF-8 byte offset `offset` in `text`. */
function place(text: string, offset: number): Position {
	const before = new TextDecoder().decode(new TextEncoder().encode(text).subarray(0, offset));
	const lines = before.split('\n');
	return { line: lines.length, column: lines.at(-1)!.length + 1 };
}

const FIRST: Position = { line: 1, column: 1 };

/** The findings of the linter in `text`. */
export function readLint(diagnostics: Diagnostic[], text: string): Problem[] {
	return diagnostics.map(({ code, message, severity, labels: [label] }) => ({
		start: label ? place(text, label.span.offset) : FIRST,
		end: label ? place(text, label.span.offset + label.span.length) : FIRST,
		// Such as `svelte(no-at-html-tags)` and `eslint(no-unused-vars)`, whose plugin goes unsaid in
		// a configuration.
		rule:
			code?.replace(/^(\w+)\((.*)\)$/, (_, plugin, rule) =>
				plugin === 'eslint' ? rule : plugin === 'TS' ? `TS${rule}` : `${plugin}/${rule}`,
			) ?? null,
		message,
		severity: severity === 'error' ? 'error' : 'warning',
	}));
}

/** A report of the compiler, whose columns start at 0. */
type Report = Pick<Warning, 'code' | 'message' | 'start' | 'end'>;

function readReport({ code, message, start, end }: Report, severity: Problem['severity']): Problem {
	const from = start ? { line: start.line, column: start.column + 1 } : FIRST;
	return {
		start: from,
		end: end ? { line: end.line, column: end.column + 1 } : from,
		rule: code,
		message,
		severity,
	};
}

/** What `compile` returns or throws. */
export function readCompile(compile: () => CompileResult): {
	script?: string;
	stylesheet?: string;
	problems: Problem[];
} {
	try {
		const { js: script, css: stylesheet, warnings } = compile();
		return {
			script: script.code,
			stylesheet: stylesheet?.code,
			problems: warnings.map((warning) => readReport(warning, 'warning')),
		};
	} catch (error) {
		// Any other error is a fault of rsvelte, not of the source.
		if (!(error instanceof Error && 'code' in error && 'start' in error)) throw error;
		return { problems: [readReport(error as unknown as Report, 'error')] };
	}
}

const indent = (line: string) => line.length - line.trimStart().length;

/**
 * Moves problems of code without its types back to the source. Removing types keeps the other lines,
 * so a line that the source has once is the same line; any other problem goes to the first line.
 */
export function restoreLines(problems: Problem[], code: string, source: string): Problem[] {
	const codeLines = code.split('\n').map((line) => line.trimStart());
	const sourceLines = source.split('\n');
	const trimmed = sourceLines.map((line) => line.trimStart());
	return problems.map((problem) => {
		const text = codeLines[problem.start.line - 1]!;
		const index = trimmed.indexOf(text);
		if (index === -1 || trimmed.lastIndexOf(text) !== index) {
			const first = { line: 1, column: 1 };
			return { ...problem, start: first, end: first };
		}
		const shift = indent(sourceLines[index]!) - indent(code.split('\n')[problem.start.line - 1]!);
		const start = { line: index + 1, column: problem.start.column + shift };
		const oneLine = problem.end.line === problem.start.line;
		return {
			...problem,
			start,
			end: oneLine ? { line: index + 1, column: problem.end.column + shift } : start,
		};
	});
}

/** Problems in source order, without the ones that two tools both report. */
export function mergeProblems(problems: Problem[]): Problem[] {
	const seen = new Set<string>();
	return problems
		.filter(({ start, message }) => {
			const key = `${start.line}:${start.column}:${message}`;
			return !seen.has(key) && seen.add(key);
		})
		.toSorted((a, b) => a.start.line - b.start.line || a.start.column - b.start.column);
}
