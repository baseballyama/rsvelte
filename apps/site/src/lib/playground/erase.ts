// Compiles a TypeScript file to JavaScript, and checks the syntax of a JavaScript file.

import { tsc } from '@tsrs/wasm';
import type { Problem } from './problems.ts';

const OPTIONS =
	'--noCheck --noLib --noResolve --allowJs --verbatimModuleSyntax --target esnext --module esnext --outDir /out'.split(
		' ',
	);

export async function eraseTypes(
	name: string,
	text: string,
): Promise<{ code?: string; problems: Problem[] }> {
	const path = `/${name}`;
	const { files, diagnostics = [] } = await tsc([path, ...OPTIONS], {
		cwd: '/',
		files: { [path]: text },
		diagnostics: 'json',
	});
	const problems: Problem[] = [];
	// A diagnostic of no file says that `--noLib` leaves the global types out.
	for (const { fileName, startPosition, endPosition, code, text: message } of diagnostics)
		if (fileName === path && startPosition && endPosition)
			problems.push({
				start: { line: startPosition.line + 1, column: startPosition.character + 1 },
				end: { line: endPosition.line + 1, column: endPosition.character + 1 },
				rule: `TS${code}`,
				message,
				severity: 'error',
			});
	if (problems.length > 0) return { problems };
	// JavaScript runs as it is written.
	if (!name.endsWith('.ts')) return { code: text, problems };
	const [code] = Object.values(files ?? {});
	if (code === undefined) throw new Error(`TypeScript wrote nothing for ${name}`);
	return { code, problems };
}
