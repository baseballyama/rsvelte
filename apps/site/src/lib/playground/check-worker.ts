// Lints and type checks apart from the compiler's worker, so that the preview does not wait for the
// linter and TypeScript, which are larger than the compiler.

import declarations from '#generated/declarations.json';
import type { Problem } from './problems.ts';
import type { ProjectFile } from './project.ts';
import { retrying } from './retry.ts';

export type Request = {
	/** The files that parse. */
	lint: ProjectFile[];
	/** The project, unless its build has an error. */
	types?: ProjectFile[];
};
export type Kind = keyof Request;
export type Response =
	| { kind: Kind; problems: Record<string, Problem[]>; time: number }
	| { kind: 'done' }
	| { kind: 'failed'; message: string };

// oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker's has no origin
const send = (response: Response) => self.postMessage(response);

// The packages fetch their WebAssembly with the global function.
self.fetch = retrying(self.fetch);

async function report(kind: Kind, run: () => Promise<Record<string, Problem[]>>) {
	const start = performance.now();
	const problems = await run();
	send({ kind, problems, time: performance.now() - start });
}

self.addEventListener('message', async ({ data }: MessageEvent<Request>) => {
	try {
		const { lintFiles } = await import('./lint.ts');
		await report('lint', () => lintFiles(data.lint));
		const { types } = data;
		if (types) {
			const { checkTypes } = await import('./types.ts');
			await report('types', () => checkTypes(declarations, types));
		}
		send({ kind: 'done' });
	} catch (error) {
		send({ kind: 'failed', message: error instanceof Error ? error.message : String(error) });
	}
});
