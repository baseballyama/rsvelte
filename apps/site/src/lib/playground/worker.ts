// Compiles and parses off the page's thread, and formats, with a module that loads on the first use.

import runtime from '#generated/runtime.json';
import type { Runtime } from './link.ts';
import type { Build, ProjectFile } from './project.ts';
import { retrying } from './retry.ts';

export type Request =
	| { id: number; kind: 'build'; files: ProjectFile[] }
	| { id: number; kind: 'format' | 'parse'; file: ProjectFile };
export type Response =
	| { kind: 'loaded'; runtime: Runtime; version: string }
	| { kind: 'failed'; message: string }
	| { kind: 'answer'; id: number; value: Build | string | object }
	| { kind: 'error'; id: number; message: string; fatal: boolean };

// oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker's has no origin
const send = (response: Response) => self.postMessage(response);

// The packages fetch their WebAssembly with the global function.
self.fetch = retrying(self.fetch);

async function load() {
	// Imported here, so that a module that does not load is reported to the page.
	const [{ VERSION, parse }, { Builder }] = await Promise.all([
		import('@rsvelte/rsvelte/compiler'),
		import('./builder.ts'),
	]);
	send({ kind: 'loaded', runtime, version: VERSION });
	return { builder: new Builder(runtime), parse };
}

const ready = load();
ready.catch((error: unknown) => send({ kind: 'failed', message: String(error) }));

self.addEventListener('message', async ({ data }: MessageEvent<Request>) => {
	const { builder, parse } = await ready;
	const answer = async () => {
		switch (data.kind) {
			case 'build':
				return builder.build(data.files);
			case 'format':
				return (await import('./format.ts')).formatFile(data.file);
			case 'parse':
				return parse(data.file.text, { filename: data.file.name, modern: true });
		}
	};
	try {
		send({ kind: 'answer', id: data.id, value: await answer() });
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
