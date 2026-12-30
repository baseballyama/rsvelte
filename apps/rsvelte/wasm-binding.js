// The compiler of the WebAssembly module, as the Node.js addon's.

/**
 * @typedef {{
 *   version(): string,
 *   compile(source: string, filename?: unknown, rootDir?: unknown, generate?: unknown, dev?: unknown, hmr?: unknown, preserveWhitespace?: unknown, css?: unknown, customElement?: unknown, cssHash?: unknown, experimentalAsync?: unknown, customRenderer?: unknown): import('./compiler-api.js').Outcome,
 *   compileModule(source: string, filename?: unknown, rootDir?: unknown, generate?: unknown, dev?: unknown, experimentalAsync?: unknown): import('./compiler-api.js').Outcome,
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
		compile: wasm.compile,
		compileModule: wasm.compileModule,
		parse(source, loose, epoch, known) {
			const parsed = wasm.parse(encoder.encode(source), loose, epoch, known);
			try {
				const { tokens, literals, kinds, epoch: from, first, keys, error } = parsed;
				return { tokens, literals, kinds, epoch: from, first, keys, error };
			} finally {
				parsed.free();
			}
		},
	};
}
