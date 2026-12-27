// The page's side of the worker that runs rsvelte.

import type { Runtime } from './link.ts';
import type { Build, ProjectFile } from './project.ts';
import type { Request, Response } from './worker.ts';

type Loaded = { runtime: Runtime; version: string };
type Work =
	| { kind: 'build'; files: ProjectFile[] }
	| { kind: 'format' | 'parse'; file: ProjectFile };
type Answer = Build | string | object;

export class Compiler {
	readonly loaded: Promise<Loaded>;
	#resolveLoaded: (loaded: Loaded) => void;
	#rejectLoaded: (error: Error) => void;
	#worker: Worker;
	#pending = new Map<number, PromiseWithResolvers<Answer>>();
	#lastId = 0;

	constructor() {
		const loaded = Promise.withResolvers<Loaded>();
		this.loaded = loaded.promise;
		this.#resolveLoaded = loaded.resolve;
		this.#rejectLoaded = loaded.reject;
		this.#worker = this.#start();
	}

	build(files: ProjectFile[]): Promise<Build> {
		return this.#ask({ kind: 'build', files }) as Promise<Build>;
	}

	format(file: ProjectFile): Promise<string> {
		return this.#ask({ kind: 'format', file }) as Promise<string>;
	}

	/** The syntax tree of a component that has no syntax error. */
	parse(file: ProjectFile): Promise<object> {
		return this.#ask({ kind: 'parse', file }) as Promise<object>;
	}

	stop() {
		this.#worker.terminate();
	}

	#start(): Worker {
		const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
		worker.addEventListener('message', ({ data }: MessageEvent<Response>) => this.#receive(data));
		worker.addEventListener('error', ({ message }) =>
			this.#rejectLoaded(new Error(message || 'the worker did not start')),
		);
		return worker;
	}

	#ask(work: Work): Promise<Answer> {
		const id = ++this.#lastId;
		const answer = Promise.withResolvers<Answer>();
		this.#pending.set(id, answer);
		// oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker's has no origin
		this.#worker.postMessage({ id, ...work } satisfies Request);
		return answer.promise;
	}

	#receive(response: Response) {
		switch (response.kind) {
			case 'loaded':
				return this.#resolveLoaded(response);
			case 'failed':
				return this.#rejectLoaded(new Error(response.message));
			case 'answer':
				this.#pending.get(response.id)?.resolve(response.value);
				this.#pending.delete(response.id);
				return;
			case 'error': {
				const error = new Error(response.message);
				if (!response.fatal) {
					this.#pending.get(response.id)?.reject(error);
					this.#pending.delete(response.id);
					return;
				}
				for (const { reject } of this.#pending.values()) reject(error);
				this.#pending.clear();
				this.#worker.terminate();
				this.#worker = this.#start();
			}
		}
	}
}
