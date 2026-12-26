// What the compiler and the linter report about one file.

/** A 1-based line and column, in UTF-16 code units. */
export type Position = { line: number; column: number };

export type Problem = {
	start: Position;
	end: Position;
	rule: string | null;
	message: string;
	severity: 'error' | 'warning';
};

/** The result of `runPipeline`. */
type Step = {
	files: { name: string; text: string }[];
	diagnostics: {
		code: string;
		message: string;
		severity: string;
		start: Position;
		end: Position;
	}[];
};
type PipelineResult = { ok: true; steps: Step[] } | { ok: false; message: string };

type LintFile = {
	// A finding of no rule is a parse error, which has no end, or an unused directive comment.
	findings: { rule: string | null; message: string; start: Position; end: Position | null }[];
};

/** The files a pipeline run wrote and the problems it found. */
export function readPipeline(json: string): { files: Map<string, string>; problems: Problem[] } {
	const result: PipelineResult = JSON.parse(json);
	const files = new Map<string, string>();
	if (!result.ok) {
		const start = { line: 1, column: 1 };
		const { message } = result;
		return { files, problems: [{ start, end: start, rule: null, message, severity: 'error' }] };
	}
	const problems: Problem[] = [];
	for (const step of result.steps) {
		for (const { start, end, code, message, severity } of step.diagnostics)
			problems.push({
				start,
				end,
				rule: code,
				message,
				severity: severity === 'error' ? 'error' : 'warning',
			});
		for (const file of step.files) {
			if (file.name !== 'lint.json') {
				files.set(file.name, file.text);
				continue;
			}
			const lint: LintFile = JSON.parse(file.text);
			// `lint.json` has no severity; a finding reads as a warning.
			for (const finding of lint.findings)
				problems.push({ ...finding, end: finding.end ?? finding.start, severity: 'warning' });
		}
	}
	return { files, problems };
}

/** A report of `compile`, whose columns start at 0. */
type Report = { code: string; message: string; start: Position; end: Position };

type Compiled = { warnings: Report[] } & Record<'js', { code: string }> &
	Record<'css', { code: string } | null>;
type CompileOutcome = { compiled: Compiled } | { error: Report };

export function readCompile(json: string): {
	script?: string;
	stylesheet?: string;
	problems: Problem[];
} {
	const outcome: CompileOutcome = JSON.parse(json);
	const problem = (report: Report, severity: Problem['severity']): Problem => ({
		start: { line: report.start.line, column: report.start.column + 1 },
		end: { line: report.end.line, column: report.end.column + 1 },
		rule: report.code,
		message: report.message,
		severity,
	});
	if ('error' in outcome) return { problems: [problem(outcome.error, 'error')] };
	const { js: script, css: stylesheet, warnings } = outcome.compiled;
	return {
		script: script.code,
		stylesheet: stylesheet?.code,
		problems: warnings.map((warning) => problem(warning, 'warning')),
	};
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
