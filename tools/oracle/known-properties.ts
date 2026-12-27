import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { Packed } from './packed.ts';

// `oracle known-properties`: vendor the CSS properties eslint-plugin-svelte checks style directives
// against, from the known-css-properties it installs.
export async function main(): Promise<void> {
	const require = createRequire(path.join(import.meta.dirname, 'package.json'));
	const root = fileURLToPath(new URL('../../', import.meta.url));
	const plugin = createRequire(require.resolve('eslint-plugin-svelte/package.json'));
	const known = path.dirname(plugin.resolve('known-css-properties/package.json'));
	const all: { properties: string[] } = JSON.parse(
		readFileSync(path.join(known, 'data/all.json'), 'utf8'),
	);
	// Sorted by bytes, as the table is binary-searched by bytes.
	const names = [...new Set(all.properties)].toSorted((left, right) =>
		Buffer.compare(Buffer.from(left), Buffer.from(right)),
	);
	const packed = new Packed();
	const rows = names.map((name) => `    ${packed.text(name)},\n`).join('');
	writeFileSync(
		path.join(root, 'crates/languages/css/syntax/src/vendor/known_properties.rs'),
		[
			`// known-css-properties ${JSON.parse(readFileSync(path.join(known, 'package.json'), 'utf8')).version}\n`,
			'use rsvelte_kernel::source::packed::{Strings, Text};\n',
			`pub(crate) static KNOWN: &[Text] = &[\n${rows}];\n`,
			packed.strings('pub(crate)'),
		].join('\n'),
	);
	console.log(`Wrote ${names.length} known CSS properties`);
}
