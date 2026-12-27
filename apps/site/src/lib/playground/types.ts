// Type checks a project with TypeScript, as `rsvelte typecheck` does.

import { tsc } from '@tsrs/wasm';
import type { Problem } from './problems.ts';
import type { ProjectFile } from './project.ts';

type FilesCheck = (typeof import('#generated/wasm/rsvelte_browser.js'))['FilesCheck'];

/** A finding of `FilesCheck.finish`, whose positions start at 0. */
type Finding = {
	severity: Problem['severity'];
	code: string;
	message: string;
	start: { line: number; character: number };
	end: { line: number; character: number };
};

/**
 * Gives a stylesheet and a package from a CDN, neither of which has types here, the type `any`. A
 * relative import of no file stops the build before the check.
 */
const ENVIRONMENT = { '/playground-environment.d.ts': "declare module '*';\n" };

const position = ({ line, character }: Finding['start']) => ({
	line: line + 1,
	column: character + 1,
});

/**
 * TypeScript's errors by file. `declarations` are the types of the packages, by absolute path.
 * The compiler's own findings are left out, since the build reports them.
 */
export async function checkTypes(
	Check: FilesCheck,
	declarations: Record<string, string>,
	project: ProjectFile[],
): Promise<Record<string, Problem[]>> {
	const files = {
		...declarations,
		...ENVIRONMENT,
		...Object.fromEntries(project.map(({ name, text }) => [`/${name}`, text])),
	};
	const check = new Check(JSON.stringify(files));
	const { diagnostics, stderr } = await tsc(['-p', check.tsconfig], {
		cwd: '/',
		files: { ...files, ...JSON.parse(check.files) },
		diagnostics: 'json',
	});
	if (!diagnostics) throw new Error(stderr);
	const findings: Record<string, Finding[]> = JSON.parse(check.finish(JSON.stringify(diagnostics)));
	const problems: Record<string, Problem[]> = {};
	for (const [path, found] of Object.entries(findings))
		for (const { start, end, code, message, severity } of found)
			if (code.startsWith('TS'))
				(problems[path.slice(1)] ??= []).push({
					start: position(start),
					end: position(end),
					rule: code,
					message,
					severity,
				});
	return problems;
}
