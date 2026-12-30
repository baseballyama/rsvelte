// The official svelte/compiler API over a binding of rsvelte's compiler, the Node.js addon or the
// WebAssembly module. An option this compiler does not take, or takes only at its default, throws
// instead of being ignored.
import { sourceMap } from './source-map.js';
import { held, syntaxTree } from './syntax-tree.js';

/**
 * What a binding returns and takes.
 * @typedef {{ line: number, column: number, character: number }} Position
 * @typedef {{ code: string, message: string, filename?: string, start: Position, end: Position, before?: 'runes' | 'css' }} Report The function svelte has not asked yet when it raises an error.
 * @typedef {{ runes(): void, customElement(): unknown, css(): unknown }} Ask
 * @typedef {(name: string, filename: string, css: string) => string} Hash
 * @typedef {[code: string, map: string, warnings: string, sets: string, stylesheet?: string, stylesheetMap?: string]} Compiled The options `<svelte:options>` sets, `sets`, are separated by spaces.
 * @typedef {Compiled | [error: string]} Outcome The error and the warnings are JSON, a Report and a Report[].
 * @typedef {{ tokens?: Uint32Array | null, literals?: string | null, kinds?: string | null, epoch?: number | null, first?: number | null, keys?: string | null, error?: string | null }} Parsed
 * @typedef {{
 *   VERSION: string,
 *   compile(source: string, filename?: unknown, rootDir?: unknown, generate?: unknown, dev?: unknown, hmr?: unknown, preserveWhitespace?: unknown, css?: unknown, customElement?: unknown, cssHash?: Hash): Outcome,
 *   compileModule(source: string, filename?: unknown, rootDir?: unknown, generate?: unknown, dev?: unknown): Outcome,
 *   parse(source: string, loose: boolean, epoch: number, known: number): Parsed,
 * }} Compiler
 * @typedef {(css: unknown, customElement: unknown) => Outcome} Run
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
	'filename',
	'generate',
	'hmr',
	'preserveWhitespace',
	'rootDir',
	'sourcemap',
	'warningFilter',
]);
const MODULE = new Set(['dev', 'filename', 'generate', 'rootDir', 'warningFilter']);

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
			const hashed = hashing(options.cssHash);
			/** @type {Run} */
			const run = (css, customElement) =>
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
					hashed?.hash,
				);
			const outcome = asking(options, ask, run);
			// svelte asks `cssHash` after the functions that may still have thrown.
			if (reported(outcome)?.before === undefined) hashed?.settle();
			return result(source, options, outcome);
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
			const [filename, rootDir] = named(options);
			const generate = typed('generate', 'string', options.generate);
			const dev = typed('dev', 'boolean', options.dev);
			return result(
				source,
				options,
				binding.compileModule(source, filename, rootDir, generate, dev),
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
	// svelte asks a function for the component's filename as given, before rootDir shortens it.
	const asked = { filename: options.filename ?? '(unknown)' };
	return {
		runes: () => {
			if (typeof options.runes === 'function') check('runes', options.runes(asked));
		},
		customElement: () => {
			const { customElement } = options;
			if (typeof customElement !== 'function')
				return typed('customElement', 'boolean', customElement);
			return typed('customElement', 'boolean', customElement(asked) ?? 'nothing');
		},
		css: () =>
			typed('css', 'string', typeof options.css === 'function' ? options.css(asked) : options.css),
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
 * The `cssHash` function as the binding calls it. Two runs of one compile ask the caller's function
 * once, and what it throws waits for `settle`, since an error cannot cross the binding.
 * @param {unknown} cssHash
 */
function hashing(cssHash) {
	if (cssHash === undefined) return undefined;
	if (typeof cssHash !== 'function')
		throw new Error('rsvelte/compiler takes `cssHash` only as a function');
	/** @type {{ value: string } | { error: unknown } | undefined} */
	let answer;
	return {
		/** @type {Hash} */
		hash(name, filename, css) {
			try {
				answer ??= { value: className(cssHash({ name, filename, css, hash })) };
			} catch (error) {
				answer = { error };
			}
			return 'value' in answer ? answer.value : 'svelte';
		},
		settle() {
			if (answer && 'error' in answer) throw answer.error;
		},
	};
}

/** @param {unknown} value */
function className(value) {
	if (typeof value === 'string' && CLASS_NAME.test(value)) return value;
	throw new Error(
		`\`cssHash\` must return a valid CSS class name that does not need escaping (received ${JSON.stringify(value)})`,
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
 * The error of an outcome that has one.
 * @param {Outcome} outcome
 * @returns {Report | undefined}
 */
function reported(outcome) {
	return outcome.length === 1 ? JSON.parse(outcome[0]) : undefined;
}

/**
 * The outcome of `run`, with the `css` and `customElement` options that `ask` gives. svelte asks the
 * functions partway through, and not at all for an error it raises before them, so a compile with
 * one runs before they are asked, and again only if what they give differs. svelte asks
 * `customElement` right before `css`, so an error raised before one is raised before both.
 * @param {Record<string, unknown>} options
 * @param {Ask} ask
 * @param {Run} run
 */
function asking(options, ask, run) {
	const { runes, customElement, css } = options;
	if (![runes, customElement, css].some((option) => typeof option === 'function')) {
		ask.runes();
		const element = ask.customElement();
		return run(ask.css(), element);
	}
	const given = typeof css === 'function' ? undefined : ask.css();
	const element = typeof customElement === 'function' ? undefined : ask.customElement();
	const first = run(given, element);
	const report = reported(first);
	if (report?.before === 'runes') return first;
	// svelte takes an option that `<svelte:options>` sets over the caller's function.
	const sets = first.length === 1 ? '' : first[3];
	if (!sets.includes('runes')) ask.runes();
	if (report?.before === 'css') return first;
	const asked = ask.customElement();
	const placed = sets.includes('css') ? given : ask.css();
	const same =
		(placed ?? 'external') === (given ?? 'external') && (asked ?? false) === (element ?? false);
	return same ? first : run(placed, asked);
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

/** @param {any} fields */
function describe({ code, message, filename, start, frame }) {
	let out = `${code}: ${message}`;
	if (filename) out += `\n${filename}:${start.line}:${start.column}`;
	return `${out}\n${frame}`;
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
