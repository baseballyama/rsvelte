import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import vm from 'node:vm';
import { helperMain } from './emmet-helper.ts';
import { Packed, rows } from './packed.ts';

interface Vocabulary {
	common: string[];
	words: string[];
}

interface Config {
	snippets: Record<string, string>;
	variables: Record<string, string>;
	options: {
		inlineElements: string[];
		'output.booleanAttributes': string[];
		'stylesheet.keywords': string[];
		'stylesheet.unitless': string[];
	};
}

const list = (packed: Packed, name: string, items: string[]): string =>
	`pub(crate) static ${name}: &[Text] = &[\n${rows(items.map((item) => packed.text(item)))}];\n`;

const header = (emmet: string, helper: string): string =>
	`// emmet ${version(emmet)}, @vscode/emmet-helper ${version(helper)}\n`;

const pairs = (packed: Packed, name: string, items: Record<string, string>): string =>
	`pub(crate) static ${name}: &[(Text, Text)] = &[\n${rows(
		Object.entries(items).map(([key, value]) => `(${packed.text(key)}, ${packed.text(value)})`),
	)}];\n`;

const version = (installed: string): string =>
	JSON.parse(readFileSync(path.join(installed, 'package.json'), 'utf8')).version;

// `oracle emmet-data`: vendor the snippets, element lists and filler words of the Emmet packages
// the official Svelte language server expands abbreviations with.
export async function main(): Promise<void> {
	const helper = helperMain.slice(0, helperMain.lastIndexOf('/lib/'));
	const load = createRequire(helperMain);
	const { htmlData, cssData } = load(path.join(path.dirname(helperMain), 'data.js')) as {
		htmlData: { tags: string[] };
		cssData: { properties: string[] };
	};
	const emmetMain = load.resolve('emmet');
	const { resolveConfig } = load('emmet') as { resolveConfig(config: object): Config };
	const { snippets, variables, options } = resolveConfig({ type: 'markup', syntax: 'html' });
	const stylesheet = resolveConfig({ type: 'stylesheet', syntax: 'css' });
	// The package does not export its filler words, so they are read off its source.
	const source = readFileSync(emmetMain, 'utf8');
	const vocabulary = (name: string): Vocabulary => {
		const literal = new RegExp(`^var ${name} = (\\{[^{}]*\\});$`, 'm').exec(source)?.[1];
		if (!literal) throw new Error(`emmet has no ${name} words`);
		return vm.runInNewContext(`(${literal})`) as Vocabulary;
	};
	const emmet = emmetMain.slice(0, emmetMain.lastIndexOf('/dist/'));
	// Each crate's tables point into one string of their own, so they hold no pointers.
	const tables: [string, (packed: Packed) => string[]][] = [
		['language_independent/emmet', (packed) => [list(packed, 'TAGS', htmlData.tags)]],
		[
			'languages/html/emmet',
			(packed) => [
				pairs(packed, 'SNIPPETS', snippets),
				pairs(packed, 'VARIABLES', variables),
				list(packed, 'INLINE_ELEMENTS', options.inlineElements),
				list(packed, 'BOOLEAN_ATTRIBUTES', options['output.booleanAttributes']),
				...[
					['LATIN', 'latin'],
					['RUSSIAN', 'ru'],
					['SPANISH', 'sp'],
				].flatMap(([constant, name]) => {
					const { common, words } = vocabulary(name!);
					return [
						list(packed, `${constant}_COMMON`, [...common]),
						list(packed, `${constant}_WORDS`, [...words]),
					];
				}),
			],
		],
		[
			'languages/css/emmet',
			(packed) => [
				pairs(packed, 'SNIPPETS', stylesheet.snippets),
				list(packed, 'KEYWORDS', stylesheet.options['stylesheet.keywords']),
				list(packed, 'UNITLESS', stylesheet.options['stylesheet.unitless']),
				list(packed, 'PROPERTIES', [...new Set(cssData.properties)]),
			],
		],
	];
	const crates = path.resolve(import.meta.dirname, '../../crates');
	for (const [crate, items] of tables) {
		const packed = new Packed();
		const body = items(packed);
		const directory = path.join(crates, crate, 'src/vendor');
		mkdirSync(directory, { recursive: true });
		writeFileSync(
			path.join(directory, 'data.rs'),
			[
				header(emmet, helper),
				'use rsvelte_kernel::source::packed::{Strings, Text};\n',
				...body,
				packed.strings('pub(crate)'),
			].join('\n'),
		);
	}
}
