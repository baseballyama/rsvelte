// The official svelte/compiler API over a binding of rsvelte's compiler, the Node.js addon or the
// WebAssembly module. An option this compiler does not take, or takes only at its default, throws
// instead of being ignored.
import { sourceMap } from './source-map.js';
import { held, syntaxTree } from './syntax-tree.js';

/**
 * What a binding returns and takes.
 * @typedef {{ line: number, column: number, character: number }} Position
 * @typedef {{ code: string, message: string, filename?: string, start: Position, end: Position, before?: 'runes' | 'css', sets?: string }} Report `before` is the function svelte has not asked yet when it raises an error, `sets` as in Compiled.
 * @typedef {{ runes(): void, customElement(): unknown, css(): unknown, customRenderer(): Renderer }} Ask
 * @typedef {true | string | undefined} Renderer The module a component renders with, `true` for the DOM beside components that have one, `undefined` with the option off.
 * @typedef {(name: string, filename: string, css: string, sets: string) => string} Hash `sets` as in Compiled.
 * @typedef {[code: string, map: string, warnings: string, sets: string, stylesheet?: string, stylesheetMap?: string]} Compiled The options `<svelte:options>` sets, `sets`, are separated by spaces.
 * @typedef {Compiled | [error: string]} Outcome The error and the warnings are JSON, a Report and a Report[].
 * @typedef {{ tokens?: Uint32Array | null, literals?: string | null, kinds?: string | null, epoch?: number | null, first?: number | null, keys?: string | null, error?: string | null }} Parsed
 * @typedef {{
 *   VERSION: string,
 *   compile(source: string, filename?: unknown, rootDir?: unknown, generate?: unknown, dev?: unknown, hmr?: unknown, preserveWhitespace?: unknown, css?: unknown, customElement?: unknown, cssHash?: Hash, experimentalAsync?: unknown, customRenderer?: Renderer): Outcome,
 *   compileModule(source: string, filename?: unknown, rootDir?: unknown, generate?: unknown, dev?: unknown, experimentalAsync?: unknown): Outcome,
 *   parse(source: string, loose: boolean, epoch: number, known: number): Parsed,
 * }} Compiler
 * @typedef {{ css: unknown, customElement: unknown, customRenderer: Renderer }} Answers What the options that may be functions give.
 * @typedef {(answers: Answers, cssHash?: Hash) => Outcome} Run
 */

/**
 * Options the official compiler takes that do not change this compiler's output at these values.
 * `runes: true` is the default too: runes mode is the only mode.
 * @type {Record<string, unknown>}
 */
const DEFAULTS = {
	discloseVersion: true,
	modernAst: false,
	namespace: 'html',
	preserveComments: false,
	runes: true,
};

const COMPONENT = new Set([
	'css',
	'cssHash',
	'customElement',
	'dev',
	'experimental',
	'filename',
	'generate',
	'hmr',
	'preserveWhitespace',
	'rootDir',
	'sourcemap',
	'warningFilter',
]);
const MODULE = new Set(['dev', 'experimental', 'filename', 'generate', 'rootDir', 'warningFilter']);

/**
 * `compile`, `compileModule` and `parse` over `binding`. Throws unless `installed`, the version of
 * the svelte that runs the output, is the one whose output the binding reproduces: a component
 * compiled for one svelte can fail at mount on another.
 * @param {Compiler} binding
 * @param {string} installed
 */
export function compiler(binding, installed) {
	if (installed !== binding.VERSION) {
		throw new Error(
			`rsvelte/compiler reproduces svelte ${binding.VERSION}, but svelte ${installed} is installed: install svelte@${binding.VERSION}`,
		);
	}
	return {
		/**
		 * @param {string} source
		 * @param {Record<string, unknown>} [options]
		 */
		compile(source, options = {}) {
			const ask = taken(options, COMPONENT);
			const [filename, rootDir] = named(options);
			const generate = typed('generate', 'string', options.generate);
			const dev = typed('dev', 'boolean', options.dev);
			const hmr = typed('hmr', 'boolean', options.hmr);
			const preserveWhitespace = typed('preserveWhitespace', 'boolean', options.preserveWhitespace);
			const async = experimentalAsync(options);
			/** @type {Run} */
			const run = ({ css, customElement, customRenderer }, cssHash) =>
				binding.compile(
					source,
					filename,
					rootDir,
					generate,
					dev,
					hmr,
					preserveWhitespace,
					css,
					customElement,
					cssHash,
					async,
					customRenderer,
				);
			return result(source, options, asking(options, ask, run));
		},
		/**
		 * @param {string} source
		 * @param {Record<string, unknown>} [options]
		 */
		compileModule(source, options = {}) {
			// svelte ignores a component's options in a module, and never calls them.
			const module = { ...options };
			for (const name of ['runes', 'customElement', 'cssHash']) delete module[name];
			taken(module, MODULE);
			// It changes no module, but svelte checks it.
			if (typeof rendererOption(module) !== 'function') renderer(module, functionInput(module));
			const [filename, rootDir] = named(options);
			const generate = typed('generate', 'string', options.generate);
			const dev = typed('dev', 'boolean', options.dev);
			const async = experimentalAsync(options);
			return result(
				source,
				options,
				binding.compileModule(source, filename, rootDir, generate, dev, async),
			);
		},
		/**
		 * The modern AST, strict or loose: the legacy one is not supported.
		 * @param {string} source
		 * @param {{ modern?: boolean, loose?: boolean }} [options]
		 */
		parse(source, { modern, loose } = {}) {
			if (modern !== true) {
				throw new Error('rsvelte/compiler parses to the modern AST only: pass `modern: true`');
			}
			const parsed = binding.parse(source, Boolean(loose), ...held());
			if (parsed.error) throw compileError(diagnostic(source, JSON.parse(parsed.error)));
			return syntaxTree(/** @type {import('./syntax-tree.js').Transfer} */ (parsed));
		},
	};
}

/**
 * Throws on an option the binding does not read, unless it is at its default. Returns what asks
 * the `runes` function and what gives the `css` option, asking it if it is a function.
 * @param {Record<string, unknown>} options
 * @param {Set<string>} names
 * @returns {Ask}
 */
function taken(options, names) {
	for (const name of Object.keys(options)) {
		const value = options[name];
		if (names.has(name) || (name === 'runes' && typeof value === 'function')) continue;
		check(name, value);
	}
	if (options.generate === false)
		throw new Error('rsvelte/compiler does not take `generate: false` yet');
	const { cssHash } = options;
	const asked = functionInput(options);
	if (cssHash !== undefined && typeof cssHash !== 'function')
		throw invalidOption('cssHash should be a function, if specified', asked.filename);
	return {
		runes: () => {
			if (typeof options.runes === 'function') check('runes', options.runes(asked));
		},
		customElement: () => {
			const { customElement } = options;
			if (customElement === undefined) return undefined;
			const answer = typeof customElement === 'function' ? customElement(asked) : customElement;
			if (typeof answer === 'boolean') return answer;
			throw invalidOption('customElement should be true or false', asked.filename);
		},
		css: () =>
			typed('css', 'string', typeof options.css === 'function' ? options.css(asked) : options.css),
		customRenderer: () => renderer(options, asked),
	};
}

/**
 * Throws unless an option the binding does not read is at its default.
 * @param {string} name
 * @param {unknown} value
 */
function check(name, value) {
	if (value === undefined) return;
	if (!Object.hasOwn(DEFAULTS, name)) {
		throw new Error(`rsvelte/compiler does not take the option \`${name}\` yet`);
	}
	if (value !== DEFAULTS[name]) {
		throw new Error(`rsvelte/compiler takes \`${name}\` only as ${JSON.stringify(DEFAULTS[name])}`);
	}
}

/** What svelte's `cssHash` may return: a class name that needs no escape in a selector. */
const CLASS_NAME = /^(?:--|-?[a-zA-Z_\u0080-\uffff])[\w\u0080-\uffff-]*$/;

/**
 * The class name that the caller's `cssHash` gives.
 * @param {(input: object) => unknown} cssHash
 * @param {string} name
 * @param {string} filename
 * @param {string} css
 */
function className(cssHash, name, filename, css) {
	const value = cssHash({ name, filename, css, hash });
	if (typeof value === 'string' && CLASS_NAME.test(value)) return value;
	throw invalidOption(
		`cssHash must return a valid CSS class name that does not need escaping (received ${JSON.stringify(value)})`,
		filename,
	);
}

/**
 * The hash svelte gives a `cssHash` function to use.
 * @param {string} text
 */
function hash(text) {
	const characters = text.replace(/\r/g, '');
	let hashed = 5381;
	for (let i = characters.length; i--;) {
		hashed = ((hashed << 5) - hashed) ^ characters.charCodeAt(i);
	}
	return (hashed >>> 0).toString(36);
}

/**
 * `read`, called once at the first call: a value or an error that a later call gives again.
 * @template {unknown[]} A
 * @template T
 * @param {(...given: A) => T} read
 * @returns {(...given: A) => T}
 */
function once(read) {
	/** @type {{ value: T } | { error: unknown } | undefined} */
	let outcome;
	return (...given) => {
		if (!outcome) {
			try {
				outcome = { value: read(...given) };
			} catch (error) {
				outcome = { error };
			}
		}
		if ('error' in outcome) throw outcome.error;
		return outcome.value;
	};
}

/**
 * The outcome of `run`, with what `ask` gives for the options that may be functions. svelte asks the
 * functions partway through, in the order of `answers` and then `cssHash`, and not at all for an
 * error it raises before them. So a compile runs before they are asked, or up to where it needs the
 * hash, and again only if what they give differs.
 * @param {Record<string, unknown>} options
 * @param {Ask} ask
 * @param {Run} run
 */
function asking(options, ask, run) {
	const customRenderer = rendererOption(options);
	/** @type {Answers} */
	const given = {
		css: typeof options.css === 'function' ? undefined : ask.css(),
		customElement: typeof options.customElement === 'function' ? undefined : ask.customElement(),
		// A function turns the option on, whatever it gives for this component.
		customRenderer: typeof customRenderer === 'function' ? true : ask.customRenderer(),
	};
	const answers = once((/** @type {string} */ sets) => {
		// svelte takes an option that `<svelte:options>` sets over the caller's function.
		if (!sets.includes('runes')) ask.runes();
		const customElement = ask.customElement();
		return {
			customElement,
			css: sets.includes('css') ? given.css : ask.css(),
			customRenderer: sets.includes('customRenderer') ? given.customRenderer : ask.customRenderer(),
		};
	});
	const { cssHash } = options;
	/** @type {{ error: unknown } | undefined} */
	let thrown;
	/** What the run compiles with. */
	let current = given;
	const hashed = once((/** @type {Parameters<Hash>} */ ...[name, filename, css]) =>
		className(/** @type {(input: object) => unknown} */ (cssHash), name, filename, css),
	);
	/** @type {Hash | undefined} */
	const asked =
		cssHash === undefined
			? undefined
			: (...question) => {
					try {
						// A run with other answers takes this one's place, and may not reach the hash.
						if (!same(answers(question[3]), current)) return 'svelte';
						return hashed(...question);
					} catch (error) {
						// An error does not cross the binding.
						thrown = { error };
						return 'svelte';
					}
				};
	const compiled = (/** @type {Answers} */ answered) => {
		current = answered;
		const outcome = run(answered, asked);
		if (thrown) throw thrown.error;
		return outcome;
	};
	const first = compiled(given);
	/** @type {Report | undefined} */
	const report = first.length === 1 ? JSON.parse(first[0]) : undefined;
	if (report?.before === 'runes') return first;
	const sets = report ? (report.sets ?? '') : /** @type {Compiled} */ (first)[3];
	if (report?.before === 'css') {
		if (!sets.includes('runes')) ask.runes();
		return first;
	}
	const answered = answers(sets);
	return same(answered, given) ? first : compiled(answered);
}

/**
 * Whether a compile with `a` gives what one with `b` does.
 * @param {Answers} a
 * @param {Answers} b
 */
function same(a, b) {
	return (
		(a.css ?? 'external') === (b.css ?? 'external') &&
		(a.customElement ?? false) === (b.customElement ?? false) &&
		a.customRenderer === b.customRenderer
	);
}

/**
 * An option's value; throws unless it has the type the binding takes, whose own error could not
 * name the option.
 * @param {string} name
 * @param {'boolean' | 'string'} type
 * @param {unknown} value
 */
function typed(name, type, value) {
	if (value !== undefined && value !== null && typeof value !== type)
		throw new Error(`rsvelte/compiler takes \`${name}\` only as a ${type}`);
	return value;
}

/**
 * `experimental.async`; throws on another experimental option, which the binding does not read.
 * @param {Record<string, unknown>} options
 */
function experimentalAsync({ experimental }) {
	if (experimental === undefined || experimental === null) return undefined;
	if (typeof experimental !== 'object')
		throw new Error('rsvelte/compiler takes `experimental` only as an object');
	const {
		async,
		customRenderer: _,
		...others
	} = /** @type {Record<string, unknown>} */ (experimental);
	for (const name of Object.keys(others)) {
		if (others[name] !== undefined)
			throw new Error(`rsvelte/compiler does not take the option \`experimental.${name}\` yet`);
	}
	return typed('experimental.async', 'boolean', async);
}

/**
 * What svelte asks an option's function: the component's filename as given, before rootDir
 * shortens it.
 * @param {Record<string, unknown>} options
 */
function functionInput({ filename }) {
	return { filename: filename ?? '(unknown)' };
}

/** @param {Record<string, unknown>} options */
function rendererOption({ experimental }) {
	return /** @type {Record<string, unknown>} */ (experimental ?? {}).customRenderer;
}

/**
 * `experimental.customRenderer` for one component, asking it if it is a function.
 * @param {Record<string, unknown>} options
 * @param {{ filename: unknown }} asked
 * @returns {Renderer}
 */
function renderer(options, asked) {
	const customRenderer = rendererOption(options);
	if (customRenderer === undefined || customRenderer === true) return customRenderer;
	const name = 'experimental.customRenderer';
	if (typeof customRenderer === 'string') {
		if (/^\.\.?([/\\]|$)/.test(customRenderer)) {
			throw invalidOption(
				`${name} cannot be a relative path, because it would be resolved relative to each component. Use a package name, an alias or an absolute path instead (received "${customRenderer}")`,
				asked.filename,
			);
		}
		return customRenderer;
	}
	if (typeof customRenderer !== 'function') {
		throw invalidOption(
			`${name} should be true, a string or a function, if specified`,
			asked.filename,
		);
	}
	const module = customRenderer(asked);
	if (module === null) return true;
	if (typeof module === 'string') return module;
	throw invalidOption(`${name} function must return a string or null`, asked.filename);
}

/**
 * The `filename` and the `rootDir` the binding takes. `rootDir` defaults to the working directory
 * where there is one, as svelte's does.
 * @param {Record<string, unknown>} options
 * @returns {[string | undefined, string | undefined]}
 */
function named({ filename, rootDir = globalThis.process?.cwd?.() }) {
	return [
		typeof filename === 'string' ? filename : undefined,
		typeof rootDir === 'string' ? rootDir : undefined,
	];
}

/**
 * The official result. It runs once between two compiles, when the engine's code is out of the
 * processor's caches, so each built-in it calls costs far more than in a loop of its own.
 * @param {string} source
 * @param {Record<string, unknown>} options
 * @param {Outcome} outcome
 */
function result(source, options, outcome) {
	if (outcome.length === 1) {
		throw compileError(diagnostic(source, JSON.parse(outcome[0])));
	}
	const [code, map, warnings, , stylesheet, stylesheetMap] = outcome;
	return {
		js: { code, map: sourceMap(map, source, options.sourcemap) },
		css:
			stylesheet === undefined || stylesheetMap === undefined
				? null
				: { code: stylesheet, map: sourceMap(stylesheetMap, source, options.sourcemap) },
		warnings: warnings === '[]' ? [] : filtered(source, options, warnings),
		metadata: { runes: true },
	};
}

/**
 * The warnings that `warningFilter` keeps.
 * @param {string} source
 * @param {Record<string, unknown>} options
 * @param {string} warnings
 */
function filtered(source, options, warnings) {
	const filter = /** @type {(warning: unknown) => boolean} */ (
		typeof options.warningFilter === 'function' ? options.warningFilter : () => true
	);
	return /** @type {Report[]} */ (JSON.parse(warnings))
		.map((warning) => diagnostic(source, warning, 'CompileWarning'))
		.filter((warning) => filter(warning));
}

/**
 * The fields of svelte's CompileDiagnostic.
 * @param {string} source
 * @param {Report} report
 * @param {string} [name]
 */
function diagnostic(source, { code, message, filename, start, end }, name = 'CompileError') {
	const fields = {
		code,
		message,
		...(filename === undefined ? {} : { filename }),
		position: [start.character, end.character],
		start,
		end,
		frame: codeFrame(source, start.line - 1, end.column),
	};
	return Object.defineProperties(fields, {
		name: { value: name },
		toString: { value: () => describe(fields) },
	});
}

/** @param {any} fields */
function compileError(fields) {
	const error = new Error(fields.message);
	error.stack = '';
	Object.assign(error, fields);
	error.name = 'CompileError';
	error.toString = () => describe(fields);
	return error;
}

/**
 * svelte's error for an option's value, which has no position.
 * @param {string} details
 * @param {unknown} filename
 */
function invalidOption(details, filename) {
	const code = 'options_invalid_value';
	const message = `Invalid compiler option: ${details}\nhttps://svelte.dev/e/${code}`;
	const file = String(filename).replaceAll('\\', '/');
	return compileError({ code, message, ...(file === '(unknown)' ? {} : { filename: file }) });
}

/** @param {any} fields */
function describe({ code, message, filename, start, frame }) {
	let out = `${code}: ${message}`;
	if (filename) out += `\n${filename}`;
	if (filename && start) out += `:${start.line}:${start.column}`;
	return frame === undefined ? out : `${out}\n${frame}`;
}

/** @param {string} line */
const tabsToSpaces = (line) => line.replace(/^\t+/, (tabs) => tabs.split('\t').join('  '));

/**
 * svelte's code frame: two lines before the line, the line with a caret at `column`, two after.
 * @param {string} source
 * @param {number} line
 * @param {number} column
 */
function codeFrame(source, line, column) {
	const lines = source.split('\n');
	const first = Math.max(0, line - 2);
	const last = Math.min(line + 3, lines.length);
	const digits = String(last + 1).length;
	return lines
		.slice(first, last)
		.map((content, i) => {
			const number = String(i + first + 1).padStart(digits, ' ');
			if (first + i !== line) return `${number}: ${tabsToSpaces(content)}`;
			const caret = ' '.repeat(digits + 2 + tabsToSpaces(content.slice(0, column)).length) + '^';
			return `${number}: ${tabsToSpaces(content)}\n${caret}`;
		})
		.join('\n');
}
