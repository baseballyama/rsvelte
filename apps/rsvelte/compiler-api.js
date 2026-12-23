// The official svelte/compiler API over a binding of rsvelte's compiler, the Node.js addon or the
// WebAssembly module. An option this compiler does not take, or takes only at its default, throws
// instead of being ignored.
import { sourceMap } from './source-map.js';
import { syntaxTree } from './syntax-tree.js';

/**
 * What a binding returns and takes.
 * @typedef {{ line: number, column: number, character: number }} Position
 * @typedef {{ code: string, message: string, start: Position, end: Position }} Report
 * @typedef {{ code: string, map?: string }} Output
 * @typedef {{ compiled?: { js: Output, css?: Output | null, warnings: Report[] }, error?: Report }} Outcome
 * @typedef {{ filename?: unknown, generate?: unknown, dev?: unknown, hmr?: unknown, preserveWhitespace?: unknown, css?: unknown }} Options
 * @typedef {{ tokens?: Uint32Array | null, literals?: string | null, kinds?: string | null, keys?: string | null, revive?: boolean, error?: Report | null }} Parsed
 * @typedef {{
 *   VERSION: string,
 *   compile(source: string, options: Options): Outcome,
 *   compileModule(source: string, options: Options): Outcome,
 *   parse(source: string, loose: boolean): Parsed,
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
			const { dev, hmr } = options;
			const taking = { ...taken(options, COMPONENT), dev, hmr };
			return result(source, options, binding.compile(source, taking));
		},
		/**
		 * @param {string} source
		 * @param {Record<string, unknown>} [options]
		 */
		compileModule(source, options = {}) {
			const taking = { ...taken(options, MODULE), dev: options.dev };
			return result(source, options, binding.compileModule(source, taking));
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
			const { tokens, literals, kinds, keys, revive, error } = binding.parse(
				source,
				Boolean(loose),
			);
			if (error) throw compileError(diagnostic(source, undefined, error));
			const tree = syntaxTree(
				/** @type {import('./syntax-tree.js').Transfer} */ ({ tokens, literals, kinds, keys }),
			);
			// A walk costs a tree as much as its parse, so only a tree with such a literal pays.
			if (revive) reviveLiterals(tree);
			return tree;
		},
	};
}

/**
 * Gives each literal the value JSON cannot hold, a bigint or a regular expression, from the field
 * that holds it, as acorn does.
 * @param {unknown} tree
 */
function reviveLiterals(tree) {
	const stack = [tree];
	while (stack.length > 0) {
		const value = /** @type {any} */ (stack.pop());
		if (value === null || typeof value !== 'object') continue;
		if (value.type === 'Literal' && value.value === null) {
			if (typeof value.bigint === 'string') value.value = BigInt(value.bigint);
			else if (value.regex) {
				try {
					value.value = new RegExp(value.regex.pattern, value.regex.flags);
				} catch {
					// A flag this engine does not know leaves the value null, as acorn does.
				}
			}
		}
		for (const key in value) stack.push(value[key]);
	}
}

/**
 * The options the binding reads; throws on any other option that is not at its default.
 * @param {Record<string, unknown>} options
 * @param {Set<string>} names
 */
function taken(options, names) {
	for (const [name, value] of Object.entries(options)) {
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
	const { generate, preserveWhitespace, css } = options;
	const filename = relative(options);
	if (generate === false) throw new Error('rsvelte/compiler does not take `generate: false` yet');
	return { filename, generate, preserveWhitespace, css };
}

/**
 * The filename below `rootDir`, which defaults to the working directory where there is one: the
 * CSS hash and the diagnostics read it.
 * @param {Record<string, unknown>} options
 */
function relative({ filename, rootDir = globalThis.process?.cwd?.() }) {
	if (typeof filename !== 'string') return undefined;
	const root = typeof rootDir === 'string' ? rootDir.replace(/\\/g, '/') : undefined;
	if (root === undefined || !filename.startsWith(root)) return filename;
	return filename.replace(root, '').replace(/^[/\\]/, '');
}

/**
 * @param {string} source
 * @param {Record<string, unknown>} options
 * @param {Outcome} outcome
 */
function result(source, options, outcome) {
	const filename = relative(options);
	if (outcome.error) throw compileError(diagnostic(source, filename, outcome.error));
	const { js, css, warnings } = /** @type {NonNullable<typeof outcome.compiled>} */ (
		outcome.compiled
	);
	const filter = /** @type {(warning: unknown) => boolean} */ (
		typeof options.warningFilter === 'function' ? options.warningFilter : () => true
	);
	return {
		js: {
			code: js.code,
			map: sourceMap(/** @type {string} */ (js.map), source, options.sourcemap),
		},
		css: css
			? {
					code: css.code,
					map: sourceMap(/** @type {string} */ (css.map), source, options.sourcemap),
				}
			: null,
		warnings: warnings
			.map((warning) => diagnostic(source, filename, warning, 'CompileWarning'))
			.filter((warning) => filter(warning)),
		metadata: { runes: true },
	};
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
