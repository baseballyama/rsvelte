// The compiler of the WebAssembly module, as the Node.js addon's: its functions return what the
// addon returns, with the reports as JSON.

/**
 * @typedef {{
 *   version(): string,
 *   compile(source: string, filename?: unknown, generate?: unknown, dev?: unknown, hmr?: unknown, preserveWhitespace?: unknown, css?: unknown): string,
 *   compileModule(source: string, filename?: unknown, generate?: unknown, dev?: unknown): string,
 *   parse(source: Uint8Array, loose: boolean, epoch: number, known: number): { tokens?: Uint32Array, literals?: string, kinds?: string, epoch?: number, first?: number, keys?: string, error?: string, free(): void },
 * }} Module
 */

// The binding copies a string into the module one character at a time; the encoder is native.
const encoder = new TextEncoder();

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
		parse(source, loose, epoch, known) {
			const parsed = wasm.parse(encoder.encode(source), loose, epoch, known);
			try {
				const error = parsed.error && JSON.parse(parsed.error);
				const { tokens, literals, kinds, epoch: from, first, keys } = parsed;
				return { tokens, literals, kinds, epoch: from, first, keys, error };
			} finally {
				parsed.free();
			}
		},
	};
}
