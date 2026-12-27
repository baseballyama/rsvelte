// The files of a playground project and what a build makes of them.

import type { Problem } from './problems.ts';

export type ProjectFile = { name: string; text: string };

/** The component that the preview mounts. */
export const ENTRY = 'App.svelte';

type Kind = 'component' | 'module' | 'script' | 'stylesheet' | 'data';

export function kindOf(name: string): Kind {
	if (name.endsWith('.svelte')) return 'component';
	if (/\.svelte\.[jt]s$/.test(name)) return 'module';
	if (name.endsWith('.css')) return 'stylesheet';
	if (name.endsWith('.json')) return 'data';
	return 'script';
}

/** Why a file cannot have this name, or nothing. */
export function nameProblem(name: string, others: readonly string[]): string | undefined {
	if (!/\.(svelte|js|ts|css|json)$/.test(name))
		return 'End the name with .svelte, .js, .ts, .css or .json.';
	if (!/^(?:[\w$-][\w$.-]*\/)*[\w$-][\w$.-]*$/.test(name))
		return 'Use letters, digits, dots and dashes.';
	if (others.includes(name)) return 'Another file has this name.';
	return undefined;
}

export type FileResult = {
	/** The source these results belong to. */
	text: string;
	client?: string;
	server?: string;
	stylesheet?: string;
	problems: Problem[];
};

export type Build = {
	files: Record<string, FileResult>;
	/** The linked modules by address, or nothing while a file has an error. */
	modules?: Record<string, string>;
	/** Milliseconds, over every file. */
	compileTime: number;
};
