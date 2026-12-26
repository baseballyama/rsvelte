// The page's side of the worker that lints and type checks.

import type { Kind, Request, Response } from './check-worker.ts';
import type { Problem } from './problems.ts';

export type Report = {
	/** The source and the problems of each file. */
	files: Record<string, { text: string; problems: Problem[] }>;
	/** Milliseconds. */
	time: number;
};

type Listener = {
	report: (kind: Kind, report: Report) => void;
	failure: (message: string) => void;
};

/** Runs one check at a time, and skips a project that a later one replaced while it waited. */
export class Checker {
	readonly #listener: Listener;
	#worker: Worker | undefined;
	#running: Request | undefined;
	#next: Request | undefined;

	constructor(listener: Listener) {
		this.#listener = listener;
	}

	check(request: Request) {
		if (this.#running) {
			this.#next = request;
			return;
		}
		this.#running = request;
		this.#worker ??= this.#start();
		// oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker's has no origin
		this.#worker.postMessage(request);
	}

	stop() {
		this.#worker?.terminate();
		this.#worker = undefined;
	}

	#start(): Worker {
		const worker = new Worker(new URL('./check-worker.ts', import.meta.url), { type: 'module' });
		worker.addEventListener('message', ({ data }: MessageEvent<Response>) => this.#receive(data));
		worker.addEventListener('error', ({ message }) =>
			this.#receive({ kind: 'failed', message: message || 'the worker did not start' }),
		);
		return worker;
	}

	#receive(response: Response) {
		if (response.kind === 'lint' || response.kind === 'types') {
			if (this.#next) return;
			const { kind, problems, time } = response;
			const files = Object.fromEntries(
				(this.#running?.[kind] ?? []).map(({ name, text }) => [
					name,
					{ text, problems: problems[name] ?? [] },
				]),
			);
			this.#listener.report(kind, { files, time });
			return;
		}
		const next = this.#next;
		this.#running = undefined;
		this.#next = undefined;
		// A failed run can leave the WebAssembly instance broken, so the next check starts another.
		if (response.kind === 'failed') {
			this.stop();
			if (!next) this.#listener.failure(response.message);
		}
		if (next) this.check(next);
	}
}
