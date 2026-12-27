import { lint } from '@rsvelte/rsvelte/lint';
import { readLint, type Problem } from './problems.ts';
import type { ProjectFile } from './project.ts';

// The defaults of `rsvelte lint`, and one Svelte rule for the example that shows findings.
const CONFIGURATION = { rules: { 'svelte/button-has-type': 'warn' } };

/** What `rsvelte lint` finds, by file. */
export async function lintFiles(files: ProjectFile[]): Promise<Record<string, Problem[]>> {
	const linted = files.filter(({ name }) => /\.(svelte|js|ts)$/.test(name));
	return Object.fromEntries(
		await Promise.all(
			linted.map(async ({ name, text }) => [
				name,
				readLint(await lint(name, text, CONFIGURATION), text),
			]),
		),
	);
}
