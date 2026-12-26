// The Emmet the official Svelte language server expands abbreviations with.
import { realpathSync } from 'node:fs';
import { readFile, stat } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import type { CompletionItem, Position } from './tasks/language-server.ts';

interface Helper {
	doComplete(
		document: unknown,
		position: Position,
		syntax: string,
		config: object,
	): { items: CompletionItem[]; isIncomplete: boolean } | undefined;
	updateExtensionsPath(paths: string[], files: object, folders: unknown[]): Promise<void>;
}

const server = realpathSync(path.join(import.meta.dirname, 'node_modules/svelte-language-server'));
const load = createRequire(path.join(server, 'package.json'));

/** Where the package `@vscode/emmet-helper` starts. */
export const helperMain: string = load.resolve('@vscode/emmet-helper');

/**
 * What `run` gives while `Math.random` counts from the same seed, as rsvelte's `Random` does: the
 * filler text of `lorem` is random.
 */
export async function withFixedRandom<T>(run: () => T | Promise<T>): Promise<T> {
	const { random } = Math;
	let state = 1;
	Math.random = () => {
		state = (state + 0x6d2b79f5) | 0;
		let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
		mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
		return ((mixed ^ (mixed >>> 14)) >>> 0) / 2 ** 32;
	};
	try {
		return await run();
	} finally {
		Math.random = random;
	}
}

/** Has Emmet read the user's files in the directories `paths`, and none it read before. */
export async function readExtensions(paths: string[]): Promise<void> {
	const { updateExtensionsPath } = load('@vscode/emmet-helper') as Helper;
	const files = {
		// The protocol of the file service numbers a directory 2.
		stat: async (uri: { fsPath: string }) => {
			const found = await stat(uri.fsPath);
			return { type: found.isDirectory() ? 2 : 1 };
		},
		readFile: (uri: { fsPath: string }) => readFile(uri.fsPath),
	};
	await updateExtensionsPath(paths, files, []);
}

/** What Emmet offers at `offset` of the one line `line` of the language `syntax`. */
export function completions(
	line: string,
	offset: number,
	syntax: string,
	config: object,
): CompletionItem[] {
	const { doComplete } = load('@vscode/emmet-helper') as Helper;
	const document = {
		offsetAt: (position: Position) => position.character,
		getText: () => line,
	};
	// The helper writes into the configuration.
	const own = structuredClone(config);
	return doComplete(document, { line: 0, character: offset }, syntax, own)?.items ?? [];
}
