// Type checks a project with TypeScript, as `rsvelte typecheck` does.

import { checkFiles, type Position } from '@rsvelte/rsvelte/check-files';
import type { Problem } from './problems.ts';
import type { ProjectFile } from './project.ts';

/**
 * Gives a stylesheet and a package from a CDN, neither of which has types here, the type `any`. A
 * relative import of no file stops the build before the check.
 */
const ENVIRONMENT = { '/playground-environment.d.ts': "declare module '*';\n" };

const position = ({ line, character }: Position) => ({
	line: line + 1,
	column: character + 1,
});

/**
 * TypeScript's errors by file. `declarations` are the types of the packages, by absolute path.
 * The compiler's own findings are left out, since the build reports them.
 */
export async function checkTypes(
	declarations: Record<string, string>,
	project: ProjectFile[],
): Promise<Record<string, Problem[]>> {
	const files = {
		...declarations,
		...ENVIRONMENT,
		...Object.fromEntries(project.map(({ name, text }) => [`/${name}`, text])),
	};
	const findings = await checkFiles(files);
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
