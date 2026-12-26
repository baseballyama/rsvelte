// Runs rsvelte's WebAssembly build off the page's thread.

import runtime from '#generated/runtime.json';
import initialize, * as bindings from '#generated/wasm/rsvelte_browser.js';
import { Builder, type Build, type ProjectFile } from './project.ts';
import type { Runtime } from './link.ts';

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

const ready = initialize().then(() => {
	send({ kind: 'loaded', runtime, version: bindings.version() });
	return new Builder(bindings, runtime);
});
ready.catch((error: unknown) => send({ kind: 'failed', message: String(error) }));

self.addEventListener('message', async ({ data }: MessageEvent<Request>) => {
	const builder = await ready;
	try {
		const value =
			data.kind === 'build' ? await builder.build(data.files) : builder.format(data.file);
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
