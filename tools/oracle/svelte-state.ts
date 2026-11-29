// svelte's analyzer tests string literals and template quasis against a global regular expression
// without resetting it (src/compiler/phases/2-analyze/visitors/Literal.js, TemplateElement.js), so
// after a match it misses the next one: a unit's `bidirectional_control_characters` warnings would
// depend on the unit a worker ran before it.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const svelte = fs.realpathSync(
	path.dirname(createRequire(import.meta.url).resolve('svelte/package.json')),
);
const patterns: { regex_bidirectional_control_characters: RegExp } = await import(
	pathToFileURL(path.join(svelte, 'src/compiler/phases/patterns.js')).href
);

/** Starts the next unit as a fresh process would. */
export function resetSvelteState(): void {
	patterns.regex_bidirectional_control_characters.lastIndex = 0;
}
