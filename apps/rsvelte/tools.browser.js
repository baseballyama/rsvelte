// The WebAssembly module of rsvelte/format and rsvelte/lint, which a page downloads once for both.
import init, * as wasm from '#wasm-tools';

await init();

export const { format, lint } = wasm;
