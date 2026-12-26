// The page's side of the worker that type checks.

import type { Problem } from './problems.ts';
import type { ProjectFile } from './project.ts';
import type { Response } from './types-worker.ts';

export type TypeReport = {
	/** The source and the errors of each file. */
	files: Record<string, { text: string; problems: Problem[] }>;
	/** Milliseconds. */
	time: number;
};

/** Runs one check at a time, and skips a project that a later one replaced while it waited. */
export class TypeChecker {
	readonly #onreport: (report: TypeReport) => void;
	readonly #onfailure: (message: string) => void;
	#worker: Worker | undefined;
	#running: ProjectFile[] | undefined;
	#next: ProjectFile[] | undefined;

	constructor(onreport: (report: TypeReport) => void, onfailure: (message: string) => void) {
		this.#onreport = onreport;
		this.#onfailure = onfailure;
	}

	check(files: ProjectFile[]) {
		if (this.#running) {
			this.#next = files;
			return;
		}
		this.#running = files;
		this.#worker ??= this.#start();
		// oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker's has no origin
		this.#worker.postMessage(files);
	}

	stop() {
		this.#worker?.terminate();
		this.#worker = undefined;
	}

	#start(): Worker {
		const worker = new Worker(new URL('./types-worker.ts', import.meta.url), { type: 'module' });
		worker.addEventListener('message', ({ data }: MessageEvent<Response>) => this.#receive(data));
		worker.addEventListener('error', ({ message }) =>
			this.#receive({ message: message || 'the worker did not start' }),
		);
		return worker;
	}

	#receive(response: Response) {
		const checked = this.#running ?? [];
		const next = this.#next;
		this.#running = undefined;
		this.#next = undefined;
		// A failed run can leave the WebAssembly instance broken, so the next check starts another.
		if (!response.problems) this.stop();
		if (next) return this.check(next);
		if (!response.problems) return this.#onfailure(response.message);
		const { problems, time } = response;
		const files = Object.fromEntries(
			checked.map(({ name, text }) => [name, { text, problems: problems[name] ?? [] }]),
		);
		this.#onreport({ files, time });
	}
}
