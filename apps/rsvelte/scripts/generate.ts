// Builds the package's WebAssembly modules into generated/wasm/ (ignored by Git) from the browser
// host: `rsvelte` is rsvelte/compiler's, `rsvelte_tools` is rsvelte/format's and rsvelte/lint's, and
// `rsvelte_check` is rsvelte/check-files's. Run from apps/rsvelte:
// `node scripts/generate.ts [--dev]`. `--dev` builds unoptimized, for the tests.

import { execFileSync } from 'node:child_process';
import { rmSync } from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';

const { values } = parseArgs({ options: { dev: { type: 'boolean', default: false } } });

const out = path.resolve(import.meta.dirname, '../generated/wasm');
rmSync(out, { recursive: true, force: true });

for (const [name, feature] of [
	['rsvelte', 'compiler'],
	['rsvelte_tools', 'tools'],
	['rsvelte_check', 'check'],
] as const) {
	execFileSync(
		'wasm-pack',
		[
			'build',
			'crates/hosts/browser',
			'--out-dir',
			out,
			'--out-name',
			name,
			'--target',
			'web',
			'--no-pack',
			values.dev ? '--dev' : '--release',
			'--',
			'--no-default-features',
			'--features',
			feature,
		],
		{ cwd: path.resolve(import.meta.dirname, '../../..'), stdio: 'inherit' },
	);
}
// wasm-pack writes these for a package of its own; this package lists its files itself.
rmSync(path.join(out, '.gitignore'), { force: true });
