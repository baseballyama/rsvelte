// A file this package publishes, where the package runs: beside this module, or, where a server
// build bundled the module into the app, in the package the app installed.
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** @param {string} file A path from the package's directory. */
export function packageFile(file) {
	const beside = fileURLToPath(new URL(file, import.meta.url));
	if (existsSync(beside)) return beside;
	const manifest = createRequire(import.meta.url).resolve('@rsvelte/rsvelte/package.json');
	return join(dirname(manifest), file);
}
