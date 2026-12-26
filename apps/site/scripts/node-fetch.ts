// Lets Node load a WebAssembly module as a page does: `fetch` reads a `file:` URL.

import { readFile } from 'node:fs/promises';

globalThis.fetch = async (input) =>
	new Response(await readFile(new URL(input instanceof Request ? input.url : input)), {
		headers: { 'content-type': 'application/wasm' },
	});
