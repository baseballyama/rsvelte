// Stores a project in a link: JSON, deflated, in the URL-safe Base64 alphabet.

import { ENTRY, type ProjectFile } from './project.ts';

async function pipe(bytes: Uint8Array<ArrayBuffer>, transform: GenericTransformStream) {
	const stream = new Blob([bytes]).stream().pipeThrough(transform);
	return new Uint8Array(await new Response(stream).arrayBuffer());
}

export async function encodeProject(files: ProjectFile[]): Promise<string> {
	const json = JSON.stringify(files.map(({ name, text }) => [name, text]));
	const bytes = await pipe(new TextEncoder().encode(json), new CompressionStream('deflate-raw'));
	return bytes.toBase64({ alphabet: 'base64url', omitPadding: true });
}

/** The project in a link, or nothing when the link is damaged. */
export async function decodeProject(encoded: string): Promise<ProjectFile[] | undefined> {
	try {
		const bytes = Uint8Array.fromBase64(encoded, { alphabet: 'base64url' });
		const json = await pipe(bytes, new DecompressionStream('deflate-raw'));
		const entries: unknown = JSON.parse(new TextDecoder().decode(json));
		if (!Array.isArray(entries)) return undefined;
		const files = entries.map(([name, text]) => ({ name: String(name), text: String(text) }));
		return files.some(({ name }) => name === ENTRY) ? files : undefined;
	} catch {
		return undefined;
	}
}
