import { mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

interface Markup {
	kind: string;
	value: string;
}

interface Item {
	name: string;
	description?: string | Markup;
	status?: unknown;
	references?: { name: string; url: string }[];
}

interface Attribute extends Item {
	values?: Item[];
	valueSet?: string;
}

interface Tag extends Item {
	attributes: Attribute[];
}

interface Provider {
	provideTags(): Tag[];
	_globalAttributes: Attribute[];
	_valueSetMap: Record<string, Item[]>;
}

type Documentation = (item: Item, settings: object, markdown: boolean) => Markup | undefined;

const version = (installed: string): string =>
	JSON.parse(readFileSync(path.join(installed, 'package.json'), 'utf8')).version;

// A Rust string literal: JSON's escapes, with each `\uXXXX` and `\b` or `\f` spelled as Rust does.
const string = (text: string): string =>
	`"${[...text]
		.map((c) => {
			if (c === '"' || c === '\\') return `\\${c}`;
			if (c === '\n') return '\\n';
			if (c === '\t') return '\\t';
			if (c === '\r') return '\\r';
			const code = c.codePointAt(0)!;
			// Characters that do not show, such as U+200B, stay readable in the source.
			const hidden = code !== 0x20 && /[\p{Cc}\p{Cf}\p{Z}]/u.test(c);
			return hidden ? `\\u{${code.toString(16)}}` : c;
		})
		.join('')}"`;

// `oracle html-data`: vendor the elements, attributes and values the official Svelte language
// server describes, with the parts of the documentation it shows for each, and the character
// references it names.
export async function main(): Promise<void> {
	const root = fileURLToPath(new URL('../../', import.meta.url));
	const server = realpathSync(
		path.join(import.meta.dirname, 'node_modules/svelte-language-server'),
	);
	const service = path.join(path.dirname(server), 'vscode-html-languageservice');
	const load = createRequire(path.join(server, 'package.json'));
	const { svelteHtmlDataProvider: provider } = load(
		path.join(server, 'dist/src/plugins/html/dataProvider.js'),
	) as { svelteHtmlDataProvider: Provider };
	const { generateDocumentation, BaselineImages } = load(
		path.join(service, 'lib/umd/languageFacts/dataProvider.js'),
	) as { generateDocumentation: Documentation; BaselineImages: Record<string, string> };
	const { entities } = load(path.join(service, 'lib/umd/parser/htmlEntities.js')) as {
		entities: Record<string, string>;
	};
	const images = Object.values(BaselineImages).map((image) => `![Baseline icon](${image})`);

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
	// Each part of the documentation the language service writes, which hover joins again.
	const entry = (item: Item): string => {
		const description = item.description
			? generateDocumentation({ name: item.name, description: item.description }, {}, true)?.value
			: undefined;
		let baseline = 'None';
		if (item.status) {
			const status = {
				name: item.name,
				status: item.status,
				browsers: (item as { browsers?: unknown }).browsers,
			};
			const label = generateDocumentation(status as Item, {}, false)!.value;
			const markdown = generateDocumentation(status as Item, {}, true)!.value;
			const image = images.indexOf(markdown.slice(0, markdown.length - label.length - 3));
			if (image < 0 || !markdown.endsWith(` _${label}_`))
				throw new Error(`baseline of ${item.name}`);
			baseline = `Some((${image}, ${text(label)}))`;
		}
		const references = (item.references ?? [])
			.map((reference) => `(${string(reference.name)}, ${string(reference.url)})`)
			.join(', ');
		return `Entry { name: ${string(item.name)}, described: ${item.description ? 'true' : 'false'}, description: ${description === undefined ? 'None' : `Some(${text(description)})`}, baseline: ${baseline}, references: &[${references}] }`;
	};
	// The provider keeps the global attributes and the value sets in fields it does not export.
	const { _globalAttributes: globalAttributes, _valueSetMap: valueSetMap } = provider;
	const sets = Object.keys(valueSetMap);
	const attribute = (a: Attribute): string =>
		`Attribute { entry: ${entry(a)}, values: &[${(a.values ?? []).map(entry).join(', ')}], value_set: ${a.valueSet && sets.includes(a.valueSet) ? `Some(${sets.indexOf(a.valueSet)})` : 'None'} }`;
	const tags = provider
		.provideTags()
		.map(
			(tag) =>
				`    (${entry(tag)}, &[\n${tag.attributes.map((a) => `        ${attribute(a)},\n`).join('')}    ]),\n`,
		)
		.join('');
	const globals = globalAttributes.map((a) => `    ${attribute(a)},\n`).join('');
	const valueSets = sets
		.map((name) => `    (${string(name)}, &[${valueSetMap[name]!.map(entry).join(', ')}]),\n`)
		.join('');
	const header = `// svelte-language-server ${version(server)}, vscode-html-languageservice ${version(service)}\n`;
	const body = [
		'use crate::elements::{Attribute, Entry};\n',
		`pub(in crate::elements) static TAGS: &[(Entry, &[Attribute])] = &[\n${tags}];\n`,
		`pub(in crate::elements) static GLOBAL_ATTRIBUTES: &[Attribute] = &[\n${globals}];\n`,
		`pub(in crate::elements) static VALUE_SETS: &[(&str, &[Entry])] = &[\n${valueSets}];\n`,
		`pub(in crate::elements) static TEXTS: &[&str] = &[\n${texts.map((t) => `    ${string(t)},\n`).join('')}];\n`,
		`pub(in crate::elements) static ENTITIES: &[(&str, &str)] = &[\n${Object.entries(entities)
			.map(([name, value]) => `    (${string(name)}, ${string(value)}),\n`)
			.join('')}];\n`,
		`pub(in crate::elements) static BASELINE_IMAGES: &[&str] = &[\n${images.map((t) => `    ${string(t)},\n`).join('')}];\n`,
	].join('\n');
	const directory = path.join(root, 'crates/languages/svelte/editor/src/elements/vendor');
	mkdirSync(directory, { recursive: true });
	writeFileSync(path.join(directory, 'data.rs'), header + '\n' + body);
}
