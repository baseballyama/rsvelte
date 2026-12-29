// The official svelte/compiler API over a binding of rsvelte's compiler, the Node.js addon or the
// WebAssembly module. An option this compiler does not take, or takes only at its default, throws
// instead of being ignored.
import { sourceMap } from './source-map.js';
import { held, syntaxTree } from './syntax-tree.js';

/**
 * What a binding returns and takes.
 * @typedef {{ line: number, column: number, character: number }} Position
 * @typedef {{ code: string, message: string, start: Position, end: Position }} Report
 * @typedef {[code: string, map: string, warnings: string, stylesheet?: string, stylesheetMap?: string]} Compiled
 * @typedef {Compiled | [error: string]} Outcome The error and the warnings are JSON, a Report and a Report[].
 * @typedef {{ tokens?: Uint32Array | null, literals?: string | null, kinds?: string | null, epoch?: number | null, first?: number | null, keys?: string | null, error?: string | null }} Parsed
 * @typedef {{
 *   VERSION: string,
 *   compile(source: string, filename?: unknown, generate?: unknown, dev?: unknown, hmr?: unknown, preserveWhitespace?: unknown, css?: unknown): Outcome,
 *   compileModule(source: string, filename?: unknown, generate?: unknown, dev?: unknown): Outcome,
 *   parse(source: string, loose: boolean, epoch: number, known: number): Parsed,
 * }} Compiler
 */

/**
 * Options the official compiler takes that do not change this compiler's output at these values.
 * `runes: true` is the default too: runes mode is the only mode.
 * @type {Record<string, unknown>}
 */
const DEFAULTS = {
	customElement: false,
	discloseVersion: true,
	modernAst: false,
	namespace: 'html',
	preserveComments: false,
	runes: true,
};

const COMPONENT = new Set([
	'css',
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
			const css = typed('css', 'string', taken(options, COMPONENT));
			const filename = relative(options);
			const generate = typed('generate', 'string', options.generate);
			const dev = typed('dev', 'boolean', options.dev);
			const hmr = typed('hmr', 'boolean', options.hmr);
			const preserveWhitespace = typed('preserveWhitespace', 'boolean', options.preserveWhitespace);
			return result(
				source,
				filename,
				options,
				binding.compile(source, filename, generate, dev, hmr, preserveWhitespace, css),
			);
		},
		/**
		 * @param {string} source
		 * @param {Record<string, unknown>} [options]
		 */
		compileModule(source, options = {}) {
			// svelte ignores runes in a module, which is always in runes mode, and never calls it.
			const module = { ...options };
			delete module.runes;
			taken(module, MODULE);
			const filename = relative(options);
			const generate = typed('generate', 'string', options.generate);
			const dev = typed('dev', 'boolean', options.dev);
			return result(
				source,
				filename,
				options,
				binding.compileModule(source, filename, generate, dev),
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
			if (parsed.error) throw compileError(diagnostic(source, undefined, JSON.parse(parsed.error)));
			return syntaxTree(/** @type {import('./syntax-tree.js').Transfer} */ (parsed));
		},
	};
}

/**
 * Throws on an option the binding does not read, unless it is at its default. Returns the `css`
 * option, asked for this component if it is a function.
 * @param {Record<string, unknown>} options
 * @param {Set<string>} names
 */
function taken(options, names) {
	// svelte asks a function for the component's filename as given, before rootDir shortens it.
	const asking = { filename: options.filename ?? '(unknown)' };
	for (const name of Object.keys(options)) {
		const given = options[name];
		const value = name === 'runes' && typeof given === 'function' ? given(asking) : given;
		if (value === undefined || names.has(name)) continue;
		if (!Object.hasOwn(DEFAULTS, name)) {
			throw new Error(`rsvelte/compiler does not take the option \`${name}\` yet`);
		}
		if (value !== DEFAULTS[name]) {
			throw new Error(
				`rsvelte/compiler takes \`${name}\` only as ${JSON.stringify(DEFAULTS[name])}`,
			);
		}
	}
	if (options.generate === false)
		throw new Error('rsvelte/compiler does not take `generate: false` yet');
	return typeof options.css === 'function' ? options.css(asking) : options.css;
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
 * The filename with forward slashes, below `rootDir`, which defaults to the working directory
 * where there is one: the CSS hash and the diagnostics read it, as svelte's do.
 * @param {Record<string, unknown>} options
 */
function relative({ filename, rootDir = globalThis.process?.cwd?.() }) {
	if (typeof filename !== 'string') return undefined;
	const path = filename.replace(/\\/g, '/');
	const root = typeof rootDir === 'string' ? rootDir.replace(/\\/g, '/') : undefined;
	if (root === undefined || !path.startsWith(root)) return path;
	return path.replace(root, '').replace(/^[/\\]/, '');
}

/**
 * The official result. It runs once between two compiles, when the engine's code is out of the
 * processor's caches, so each built-in it calls costs far more than in a loop of its own.
 * @param {string} source
 * @param {string | undefined} filename
 * @param {Record<string, unknown>} options
 * @param {Outcome} outcome
 */
function result(source, filename, options, outcome) {
	if (outcome.length === 1) {
		throw compileError(diagnostic(source, filename, JSON.parse(outcome[0])));
	}
	const [code, map, warnings, stylesheet, stylesheetMap] = outcome;
	return {
		js: { code, map: sourceMap(map, source, options.sourcemap) },
		css:
			stylesheet === undefined || stylesheetMap === undefined
				? null
				: { code: stylesheet, map: sourceMap(stylesheetMap, source, options.sourcemap) },
		warnings: warnings === '[]' ? [] : reported(source, filename, options, warnings),
		metadata: { runes: true },
	};
}

/**
 * The warnings that `warningFilter` keeps.
 * @param {string} source
 * @param {string | undefined} filename
 * @param {Record<string, unknown>} options
 * @param {string} warnings
 */
function reported(source, filename, options, warnings) {
	const filter = /** @type {(warning: unknown) => boolean} */ (
		typeof options.warningFilter === 'function' ? options.warningFilter : () => true
	);
	return /** @type {Report[]} */ (JSON.parse(warnings))
		.map((warning) => diagnostic(source, filename, warning, 'CompileWarning'))
		.filter((warning) => filter(warning));
}

/**
 * The fields of svelte's CompileDiagnostic.
 * @param {string} source
 * @param {string | undefined} filename
 * @param {Report} report
 * @param {string} [name]
 */
function diagnostic(source, filename, { code, message, start, end }, name = 'CompileError') {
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
