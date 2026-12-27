// Compiles and links the files of a playground project.

import { compile, compileModule } from '@rsvelte/rsvelte/compiler';
import { init, parse } from 'es-module-lexer';
import type { CompileOptions, ModuleCompileOptions } from 'svelte/compiler';
import { eraseTypes } from './erase.ts';
import { fileAddress, resolveImport, rewriteImports, type Runtime } from './link.ts';
import { mergeProblems, readCompile, restoreLines, type Problem } from './problems.ts';
import { kindOf, type Build, type FileResult, type ProjectFile } from './project.ts';

type Analysis = FileResult & { preview?: string; compileTime: number };

async function timed<T>(run: () => T | Promise<T>): Promise<[T, number]> {
	const start = performance.now();
	return [await run(), performance.now() - start];
}

async function analyze({ name, text }: ProjectFile): Promise<Analysis> {
	const kind = kindOf(name);
	switch (kind) {
		case 'component': {
			const build = (options: CompileOptions) =>
				readCompile(() => compile(text, { filename: name, ...options }));
			const [client, compileTime] = await timed(() => build({ generate: 'client' }));
			return {
				text,
				// The development build, whose errors explain themselves.
				preview: build({ generate: 'client', dev: true, css: 'injected' }).script,
				client: client.script,
				server: build({ generate: 'server' }).script,
				stylesheet: client.stylesheet,
				compileTime,
				problems: client.problems,
			};
		}
		case 'module': {
			// `compileModule` reads JavaScript, as the official one does.
			const [{ code, problems }, eraseTime] = name.endsWith('.ts')
				? await timed(() => eraseTypes(name, text))
				: [{ code: text, problems: [] }, 0];
			if (code === undefined) return { text, compileTime: 0, problems };
			const build = (options: ModuleCompileOptions) =>
				readCompile(() => compileModule(code, { filename: name, ...options }));
			const [client, compileTime] = await timed(() => build({ generate: 'client' }));
			return {
				text,
				preview: build({ generate: 'client', dev: true }).script,
				client: client.script,
				server: build({ generate: 'server' }).script,
				compileTime: eraseTime + compileTime,
				problems: code === text ? client.problems : restoreLines(client.problems, code, text),
			};
		}
		case 'script': {
			const [{ code, problems }, compileTime] = await timed(() => eraseTypes(name, text));
			return {
				text,
				preview: code,
				client: code,
				server: code,
				compileTime,
				problems,
			};
		}
		case 'stylesheet':
			return {
				text,
				preview: `const style = document.createElement('style');\nstyle.textContent = ${JSON.stringify(text)};\ndocument.head.append(style);`,
				stylesheet: text,
				problems: [],
				compileTime: 0,
			};
		case 'data': {
			const result = { text, compileTime: 0 };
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

export class Builder {
	readonly #runtime: Runtime;
	// An unchanged file keeps its analysis.
	#analyses = new Map<string, Analysis>();

	constructor(runtime: Runtime) {
		this.#runtime = runtime;
	}

	async build(files: ProjectFile[]): Promise<Build> {
		await init();
		const analyses = new Map(
			await Promise.all(
				files.map(async (file): Promise<[string, Analysis]> => {
					const known = this.#analyses.get(file.name);
					return [file.name, known?.text === file.text ? known : await analyze(file)];
				}),
			),
		);
		this.#analyses = analyses;

		const modules: Record<string, string> = {};
		const results: Record<string, FileResult> = {};
		let compileTime = 0;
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
		}
		const failed = Object.values(results).some(({ problems }) =>
			problems.some(({ severity }) => severity === 'error'),
		);
		return { files: results, modules: failed ? undefined : modules, compileTime };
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
