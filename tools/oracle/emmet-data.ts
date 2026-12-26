import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import vm from 'node:vm';
import { helperMain } from './emmet-helper.ts';
import { string } from './html-data.ts';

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

const list = (name: string, items: string[]): string =>
	`pub(crate) static ${name}: &[&str] = &[\n${items.map((item) => `    ${string(item)},\n`).join('')}];\n`;

const header = (emmet: string, helper: string): string =>
	`// emmet ${version(emmet)}, @vscode/emmet-helper ${version(helper)}\n`;

const pairs = (name: string, items: Record<string, string>): string =>
	// The text of a snippet may be wider than a line of code.
	`#[rustfmt::skip]\npub(crate) static ${name}: &[(&str, &str)] = &[\n${Object.entries(items)
		.map(([key, value]) => `    (${string(key)}, ${string(value)}),\n`)
		.join('')}];\n`;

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
	const filler = [
		['LATIN', 'latin'],
		['RUSSIAN', 'ru'],
		['SPANISH', 'sp'],
	].flatMap(([constant, name]) => {
		const { common, words } = vocabulary(name!);
		return [list(`${constant}_COMMON`, [...common]), list(`${constant}_WORDS`, [...words])];
	});
	const markup = [
		pairs('SNIPPETS', snippets),
		pairs('VARIABLES', variables),
		list('INLINE_ELEMENTS', options.inlineElements),
		list('BOOLEAN_ATTRIBUTES', options['output.booleanAttributes']),
		...filler,
	];
	const styles = [
		pairs('SNIPPETS', stylesheet.snippets),
		list('KEYWORDS', stylesheet.options['stylesheet.keywords']),
		list('UNITLESS', stylesheet.options['stylesheet.unitless']),
		list('PROPERTIES', [...new Set(cssData.properties)]),
	];
	const shared = list('TAGS', htmlData.tags).replace('pub(crate)', 'pub');
	const crates = path.resolve(import.meta.dirname, '../../crates');
	for (const [crate, items] of [
		['language_independent/emmet', [shared]],
		['languages/html/emmet', markup],
		['languages/css/emmet', styles],
	] as const) {
		const directory = path.join(crates, crate, 'src/vendor');
		mkdirSync(directory, { recursive: true });
		writeFileSync(path.join(directory, 'data.rs'), [header(emmet, helper), ...items].join('\n'));
	}
}
