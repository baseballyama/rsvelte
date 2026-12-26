// Type checks off the page's thread, and apart from the compiler's worker, since TypeScript takes
// longer to load and to run than the rest.

import declarations from '#generated/declarations.json';
import initialize, { FilesCheck } from '#generated/wasm/rsvelte_browser.js';
import type { Problem } from './problems.ts';
import type { ProjectFile } from './project.ts';
import { checkTypes } from './types.ts';

export type Response =
	| { problems: Record<string, Problem[]>; time: number }
	| { problems?: undefined; message: string };

// oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker's has no origin
const send = (response: Response) => self.postMessage(response);

const ready = initialize();

self.addEventListener('message', async ({ data }: MessageEvent<ProjectFile[]>) => {
	try {
		await ready;
		const start = performance.now();
		const problems = await checkTypes(FilesCheck, declarations, data);
		send({ problems, time: performance.now() - start });
	} catch (error) {
		send({ message: error instanceof Error ? error.message : String(error) });
	}
});
