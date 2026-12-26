// Compiles, lints and links the files of a playground project.

import { init, parse } from 'es-module-lexer';
import { fileAddress, resolveImport, rewriteImports, type Runtime } from './link.ts';
import {
	mergeProblems,
	readCompile,
	readPipeline,
	restoreLines,
	type Problem,
} from './problems.ts';

type Bindings = Pick<
	typeof import('#generated/wasm/rsvelte_browser.js'),
	'compile' | 'compileModule' | 'runPipeline'
>;

export type ProjectFile = { name: string; text: string };

/** The component that the preview mounts. */
export const ENTRY = 'App.svelte';

type Kind = 'component' | 'module' | 'script' | 'stylesheet' | 'data';

function kindOf(name: string): Kind {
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

type FileResult = {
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
	lintTime: number;
};

type Analysis = FileResult & { preview?: string; compileTime: number; lintTime: number };

function timed<T>(run: () => T): [T, number] {
	const start = performance.now();
	return [run(), performance.now() - start];
}

export class Builder {
	readonly #bindings: Bindings;
	readonly #runtime: Runtime;
	// An unchanged file keeps its analysis.
	#analyses = new Map<string, Analysis>();

	constructor(bindings: Bindings, runtime: Runtime) {
		this.#bindings = bindings;
		this.#runtime = runtime;
	}

	async build(files: ProjectFile[]): Promise<Build> {
		await init();
		const analyses = new Map<string, Analysis>();
		for (const file of files) {
			const known = this.#analyses.get(file.name);
			analyses.set(file.name, known?.text === file.text ? known : this.#analyze(file));
		}
		this.#analyses = analyses;

		const modules: Record<string, string> = {};
		const results: Record<string, FileResult> = {};
		let compileTime = 0;
		let lintTime = 0;
		for (const [name, analysis] of analyses) {
			const { text, client, server, stylesheet, problems } = analysis;
			const linkProblems: Problem[] = [];
			if (analysis.preview !== undefined)
				modules[fileAddress(name)] = this.#link(name, analysis, linkProblems);
			results[name] = {
				text,
				client,
				server,
				stylesheet,
				problems: mergeProblems([...problems, ...linkProblems]),
			};
			compileTime += analysis.compileTime;
			lintTime += analysis.lintTime;
		}
		const failed = Object.values(results).some(({ problems }) =>
			problems.some(({ severity }) => severity === 'error'),
		);
		return { files: results, modules: failed ? undefined : modules, compileTime, lintTime };
	}

	format(file: ProjectFile): string {
		const plugin = kindOf(file.name) === 'component' ? 'svelte' : 'typescript';
		const { files, problems } = readPipeline(
			this.#bindings.runPipeline(file.text, file.name, plugin, 'format', true),
		);
		const error = problems.find(({ severity }) => severity === 'error');
		if (error) throw new Error(error.message);
		const [formatted] = files.values();
		return formatted ?? file.text;
	}

	#analyze({ name, text }: ProjectFile): Analysis {
		const { compile, compileModule } = this.#bindings;
		const kind = kindOf(name);
		switch (kind) {
			case 'component': {
				// The preview uses the development build, whose errors explain themselves.
				const preview = compile(text, name, 'client', true, false, false, 'injected');
				const [json, compileTime] = timed(() => compile(text, name, 'client'));
				const client = readCompile(json);
				return {
					text,
					preview: readCompile(preview).script,
					client: client.script,
					server: readCompile(compile(text, name, 'server')).script,
					stylesheet: client.stylesheet,
					compileTime,
					...this.#lint(name, text, 'svelte', client.problems),
				};
			}
			case 'module': {
				// `compileModule` reads JavaScript, as the official one does.
				const [erased, eraseTime] = name.endsWith('.ts')
					? timed(() => this.#eraseTypes(name, text))
					: [{ code: text, problems: [] }, 0];
				const { code } = erased;
				if (code === undefined)
					return { text, compileTime: 0, lintTime: 0, problems: erased.problems };
				const [json, compileTime] = timed(() => compileModule(code, name, 'client'));
				const client = readCompile(json);
				return {
					text,
					preview: readCompile(compileModule(code, name, 'client', true)).script,
					client: client.script,
					server: readCompile(compileModule(code, name, 'server')).script,
					compileTime: eraseTime + compileTime,
					...this.#lint(
						name,
						text,
						'typescript',
						code === text ? client.problems : restoreLines(client.problems, code, text),
					),
				};
			}
			case 'script': {
				const [{ code, problems }, compileTime] = timed(() => this.#eraseTypes(name, text));
				return {
					text,
					preview: code,
					client: code,
					server: code,
					compileTime,
					...this.#lint(name, text, 'typescript', problems),
				};
			}
			case 'stylesheet':
				return {
					text,
					preview: `const style = document.createElement('style');\nstyle.textContent = ${JSON.stringify(text)};\ndocument.head.append(style);`,
					stylesheet: text,
					problems: [],
					compileTime: 0,
					lintTime: 0,
				};
			case 'data': {
				const result = { text, compileTime: 0, lintTime: 0 };
				try {
					return {
						...result,
						preview: `export default ${JSON.stringify(JSON.parse(text))};`,
						problems: [],
					};
				} catch (error) {
					const start = { line: 1, column: 1 };
					const message = error instanceof Error ? error.message : String(error);
					return {
						...result,
						problems: [{ start, end: start, rule: null, message, severity: 'error' }],
					};
				}
			}
		}
	}

	/** Compiles TypeScript, or checks the syntax of JavaScript. */
	#eraseTypes(name: string, text: string): { code?: string; problems: Problem[] } {
		const { files, problems } = readPipeline(
			this.#bindings.runPipeline(text, name, 'typescript', 'compile-client', true),
		);
		return { code: files.get('js'), problems };
	}

	#lint(name: string, text: string, plugin: string, compileProblems: Problem[]) {
		// The linter would repeat a syntax error.
		if (compileProblems.some(({ severity }) => severity === 'error'))
			return { problems: compileProblems, lintTime: 0 };
		const [json, lintTime] = timed(() =>
			this.#bindings.runPipeline(text, name, plugin, 'lint', true),
		);
		return { problems: [...compileProblems, ...readPipeline(json).problems], lintTime };
	}

	#link(name: string, { text, preview = '' }: Analysis, problems: Problem[]): string {
		const names = new Set(this.#analyses.keys());
		return rewriteImports(preview, parse(preview)[0], (specifier) => {
			try {
				return resolveImport(specifier, name, names, this.#runtime.entries);
			} catch (error) {
				const { message } = error as Error;
				problems.push({ ...locate(text, specifier), rule: null, message, severity: 'error' });
				return specifier;
			}
		});
	}
}

/** Where the source first writes an import's name. */
function locate(text: string, specifier: string): Pick<Problem, 'start' | 'end'> {
	const offset = Math.max(text.search(new RegExp(`['"]${RegExp.escape(specifier)}['"]`)), 0);
	const before = text.slice(0, offset).split('\n');
	const line = before.length;
	const column = before.at(-1)!.length + 1;
	return { start: { line, column }, end: { line, column: column + specifier.length + 2 } };
}
