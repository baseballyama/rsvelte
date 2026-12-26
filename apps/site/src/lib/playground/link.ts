// Connects compiled modules to each other, to Svelte and to npm, by rewriting their imports to
// addresses that the preview's import map knows. An import map allows modules to import each other
// in a cycle, as recursive components do.

import type { Import } from 'es-module-lexer';

/** Svelte's browser build: the address of each entry point, and the code at each address. */
export type Runtime = { entries: Record<string, string>; modules: Record<string, string> };

/** Replaces each static import and each dynamic import of a literal. */
export function rewriteImports(
	code: string,
	imports: readonly Import[],
	resolve: (specifier: string) => string,
): string {
	let rewritten = '';
	let end = 0;
	for (const found of imports) {
		if (found.type === 'import-meta') continue;
		const dynamic = found.type === 'dynamic';
		if (found.specifier === undefined || (dynamic && found.glob)) continue;
		const address = resolve(found.specifier);
		// The range of a dynamic import includes its quotes.
		rewritten += code.slice(end, found.start) + (dynamic ? JSON.stringify(address) : address);
		end = found.end;
	}
	return rewritten + code.slice(end);
}

export const fileAddress = (name: string) => `playground:/${name}`;

/** The project file that a relative import names, with the extensions a bundler would try. */
function findFile(specifier: string, importer: string, names: ReadonlySet<string>) {
	const path = new URL(specifier, `file:///${importer}`).pathname.slice(1);
	const written = decodeURIComponent(path);
	const candidates = [
		written,
		...['.js', '.ts', '.svelte.js', '.svelte.ts'].map((extension) => written + extension),
		// TypeScript source imports `./x.ts` as `./x.js`.
		written.replace(/\.js$/, '.ts'),
	];
	return candidates.find((candidate) => names.has(candidate));
}

/** The address of an import, or an error that names what is missing. */
export function resolveImport(
	specifier: string,
	importer: string,
	names: ReadonlySet<string>,
	runtime: Runtime['entries'],
): string {
	if (/^\.{0,2}\//.test(specifier)) {
		const file = findFile(specifier, importer, names);
		if (file === undefined)
			throw new Error(`Cannot find ${specifier}. Add the file, or correct the import.`);
		return fileAddress(file);
	}
	if (specifier === 'svelte' || specifier.startsWith('svelte/')) {
		const entry = runtime[specifier];
		if (entry === undefined) throw new Error(`${specifier} does not run in the playground.`);
		return entry;
	}
	if (/^[a-z][a-z\d+.-]*:/i.test(specifier)) return specifier;
	// The import map gives the package the same Svelte as the project.
	return `https://esm.sh/${specifier}?external=svelte`;
}
