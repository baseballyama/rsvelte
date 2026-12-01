import { mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { string } from './html-data.ts';

interface Entry {
	name: string;
	description?: string;
	status?: string;
	baseline?: unknown;
	browsers?: string[];
	syntax?: string;
	references?: { name: string; url: string }[];
}

interface Data {
	properties: Entry[];
	atDirectives: Entry[];
	pseudoElements: Entry[];
}

type Description = (
	entry: Partial<Entry>,
	markdown: boolean,
) => { kind: string; value: string } | undefined;

const version = (installed: string): string =>
	JSON.parse(readFileSync(path.join(installed, 'package.json'), 'utf8')).version;

const optional = (value: number | undefined): string =>
	value === undefined ? 'None' : `Some(${value})`;

const names = (list: Entry[]): string =>
	[...new Set(list.map((item) => item.name))]
		.toSorted()
		.map((name) => `    ${string(name)},\n`)
		.join('');

// `oracle stylesheet-data`: vendor the properties and at-rules the official Svelte language
// server's CSS part describes, with the parts of the documentation it shows for each, and the
// names of the pseudo-elements it knows.
export async function main(): Promise<void> {
	const root = fileURLToPath(new URL('../../', import.meta.url));
	const server = realpathSync(
		path.join(import.meta.dirname, 'node_modules/svelte-language-server'),
	);
	const service = path.join(path.dirname(server), 'vscode-css-languageservice');
	const load = createRequire(path.join(service, 'package.json'));
	const { cssData } = load('./lib/umd/data/webCustomData.js') as { cssData: Data };
	const { getEntryDescription, BaselineImages } = load('./lib/umd/languageFacts/entry.js') as {
		getEntryDescription: Description;
		BaselineImages: Record<string, string>;
	};
	const images = Object.values(BaselineImages).map((image) => `![Baseline icon](${image})`);
	const describe = (entry: Partial<Entry>, markdown: boolean): string =>
		getEntryDescription(entry, markdown)?.value ?? '';

	const texts: string[] = [];
	const indices = new Map<string, number>();
	const text = (value: string): number => {
		let index = indices.get(value);
		if (index === undefined) {
			index = texts.length;
			texts.push(value);
			indices.set(value, index);
		}
		return index;
	};
	// The parts of the documentation the language service writes, which hover joins again; each
	// joined as the Rust side joins them must give the language service's own text.
	const entry = (item: Entry): string => {
		const status = item.status ? describe({ description: 'x', status: item.status }, false) : '';
		const warning = status.slice(0, -1);
		let words: string | undefined;
		let image = -1;
		if (item.baseline && !warning) {
			const { baseline, browsers } = item;
			words = describe({ description: 'x', baseline, browsers }, false).slice(3);
			const markdown = describe({ description: 'x', baseline, browsers }, true).slice(3);
			image = images.indexOf(markdown.slice(0, markdown.length - words.length - 3));
			if (image < 0 || !markdown.endsWith(` _${words}_`))
				throw new Error(`baseline of ${item.name}`);
		}
		const references = item.references ?? [];
		const joined = (markdown: boolean): string => {
			const escape = (value: string): string =>
				markdown
					? value
							.replace(/[\\`*_{}[\]()#+\-.!]/g, '\\$&')
							.replace(/</g, '&lt;')
							.replace(/>/g, '&gt;')
					: value;
			let out = warning + escape(item.description!);
			if (words !== undefined) out += markdown ? `\n\n${images[image]} _${words}_` : `\n\n${words}`;
			if (item.syntax) out += `\n\nSyntax: ${escape(item.syntax)}`;
			if (references.length > 0)
				out += `\n\n${references.map((r) => (markdown ? `[${r.name}](${r.url})` : `${r.name}: ${r.url}`)).join(' | ')}`;
			return out;
		};
		for (const markdown of [true, false]) {
			if (joined(markdown) !== describe(item, markdown))
				throw new Error(`documentation of ${item.name}`);
		}
		return `Entry { name: ${string(item.name)}, warning: ${optional(warning ? text(warning) : undefined)}, description: ${text(item.description!)}, baseline: ${words === undefined ? 'None' : `Some((${image}, ${text(words)}))`}, syntax: ${optional(item.syntax ? text(item.syntax) : undefined)}, references: &[${references.map((r) => `(${string(r.name)}, ${string(r.url)})`).join(', ')}] }`;
	};
	// An entry without a description shows no hover, as one the data does not name.
	const entries = (list: Entry[]): string =>
		list
			.filter((item) => item.description)
			.toSorted((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))
			.map((item) => `    ${entry(item)},\n`)
			.join('');
	const header = `// svelte-language-server ${version(server)}, vscode-css-languageservice ${version(service)}\n`;
	const body = [
		'use crate::stylesheet::facts::Entry;\n',
		`pub(in crate::stylesheet::facts) static PROPERTIES: &[Entry] = &[\n${entries(cssData.properties)}];\n`,
		`pub(in crate::stylesheet::facts) static AT_RULES: &[Entry] = &[\n${entries(cssData.atDirectives)}];\n`,
		`pub(in crate::stylesheet::facts) static PSEUDO_ELEMENTS: &[&str] = &[\n${names(cssData.pseudoElements)}];\n`,
		`pub(in crate::stylesheet::facts) static TEXTS: &[&str] = &[\n${texts.map((t) => `    ${string(t)},\n`).join('')}];\n`,
		`pub(in crate::stylesheet::facts) static BASELINE_IMAGES: &[&str] = &[\n${images.map((t) => `    ${string(t)},\n`).join('')}];\n`,
	].join('\n');
	const directory = path.join(root, 'crates/languages/svelte/editor/src/stylesheet/facts/vendor');
	mkdirSync(directory, { recursive: true });
	writeFileSync(path.join(directory, 'data.rs'), header + '\n' + body);
}
