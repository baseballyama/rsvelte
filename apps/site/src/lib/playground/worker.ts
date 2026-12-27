// Compiles off the page's thread, and formats, with a module that loads on the first use.

import runtime from '#generated/runtime.json';
import type { Runtime } from './link.ts';
import type { Build, ProjectFile } from './project.ts';

export type Request =
	| { id: number; kind: 'build'; files: ProjectFile[] }
	| { id: number; kind: 'format'; file: ProjectFile };
export type Response =
	| { kind: 'loaded'; runtime: Runtime; version: string }
	| { kind: 'failed'; message: string }
	| { kind: 'answer'; id: number; value: Build | string }
	| { kind: 'error'; id: number; message: string; fatal: boolean };

// oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker's has no origin
const send = (response: Response) => self.postMessage(response);

async function load() {
	// Imported here, so that a module that does not load is reported to the page.
	const [{ VERSION }, { Builder }] = await Promise.all([
		import('@rsvelte/rsvelte/compiler'),
		import('./builder.ts'),
	]);
	send({ kind: 'loaded', runtime, version: VERSION });
	return new Builder(runtime);
}

const ready = load();
ready.catch((error: unknown) => send({ kind: 'failed', message: String(error) }));

self.addEventListener('message', async ({ data }: MessageEvent<Request>) => {
	const builder = await ready;
	try {
		const value =
			data.kind === 'build'
				? await builder.build(data.files)
				: await (await import('./format.ts')).formatFile(data.file);
		send({ kind: 'answer', id: data.id, value });
	} catch (error) {
		send({
			kind: 'error',
			id: data.id,
			message: error instanceof Error ? error.message : String(error),
			// A panic traps the WebAssembly instance, which may not run correctly again.
			fatal: error instanceof WebAssembly.RuntimeError,
		});
	}
});
