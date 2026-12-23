// The compiler of the WebAssembly module, as the Node.js addon's: its functions return what the
// addon returns, with the reports as JSON.

/**
 * @typedef {{
 *   version(): string,
 *   compile(source: string, filename?: unknown, generate?: unknown, dev?: unknown, hmr?: unknown, preserveWhitespace?: unknown, css?: unknown): string,
 *   compileModule(source: string, filename?: unknown, generate?: unknown, dev?: unknown): string,
 *   parse(source: string, loose: boolean): { tokens?: Uint32Array, literals?: string, kinds?: string, keys?: string, revive: boolean, error?: string, free(): void },
 * }} Module
 */

/**
 * @param {Module} wasm
 * @returns {import('./compiler-api.js').Compiler}
 */
export function wasmBinding(wasm) {
	return {
		VERSION: wasm.version(),
		compile: (source, { filename, generate, dev, hmr, preserveWhitespace, css }) =>
			JSON.parse(wasm.compile(source, filename, generate, dev, hmr, preserveWhitespace, css)),
		compileModule: (source, { filename, generate, dev }) =>
			JSON.parse(wasm.compileModule(source, filename, generate, dev)),
		parse(source, loose) {
			const parsed = wasm.parse(source, loose);
			try {
				const error = parsed.error && JSON.parse(parsed.error);
				const { tokens, literals, kinds, keys, revive } = parsed;
				return { tokens, literals, kinds, keys, revive, error };
			} finally {
				parsed.free();
			}
		},
	};
}
