import { mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { Packed, rows } from './packed.ts';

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

	const packed = new Packed();
	const at = (value: string): string => packed.text(value);
	// The tables an element's attributes, an attribute's or a set's values and an entry's references
	// are runs of.
	const runs = { attributes: [] as string[], values: [] as string[], references: [] as string[] };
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
		const references = packed.run(
			runs.references,
			(item.references ?? []).map((reference) => `(${at(reference.name)}, ${at(reference.url)})`),
		);
		return `Entry { name: ${at(item.name)}, described: ${item.description ? 'true' : 'false'}, description: ${description === undefined ? 'None' : `Some(${text(description)})`}, baseline: ${baseline}, references: ${references} }`;
	};
	// The provider keeps the global attributes and the value sets in fields it does not export.
	const { _globalAttributes: globalAttributes, _valueSetMap: valueSetMap } = provider;
	const sets = Object.keys(valueSetMap);
	const attribute = (a: Attribute): string => {
		const head = entry(a);
		const values = packed.run(runs.values, (a.values ?? []).map(entry));
		return `Attribute { entry: ${head}, values: ${values}, value_set: ${a.valueSet ? `Some(${at(a.valueSet)})` : 'None'} }`;
	};
	const tags = provider
		.provideTags()
		.map((tag) => {
			const head = entry(tag);
			return `    (${head}, ${packed.run(runs.attributes, tag.attributes.map(attribute))}),\n`;
		})
		.join('');
	const globals = globalAttributes.map((a) => `    ${attribute(a)},\n`).join('');
	const valueSets = sets
		.map(
			(name) => `    (${at(name)}, ${packed.run(runs.values, valueSetMap[name]!.map(entry))}),\n`,
		)
		.join('');
	const header = `// svelte-language-server ${version(server)}, vscode-html-languageservice ${version(service)}\n`;
	const body = [
		'use rsvelte_kernel::source::packed::{Run, Strings, Text};\n\nuse crate::elements::{Attribute, Entry};\n',
		`pub(in crate::elements) static TAGS: &[(Entry, Run)] = &[\n${tags}];\n`,
		`pub(in crate::elements) static GLOBAL_ATTRIBUTES: &[Attribute] = &[\n${globals}];\n`,
		`pub(in crate::elements) static VALUE_SETS: &[(Text, Run)] = &[\n${valueSets}];\n`,
		`pub(in crate::elements) static TEXTS: &[Text] = &[\n${texts.map((t) => `    ${at(t)},\n`).join('')}];\n`,
		`pub(in crate::elements) static ENTITIES: &[(Text, Text)] = &[\n${Object.entries(entities)
			.map(([name, value]) => `    (${at(name)}, ${at(value)}),\n`)
			.join('')}];\n`,
		`pub(in crate::elements) static BASELINE_IMAGES: &[Text] = &[\n${images.map((t) => `    ${at(t)},\n`).join('')}];\n`,
		`pub(in crate::elements) static ATTRIBUTES: &[Attribute] = &[\n${rows(runs.attributes)}];\n`,
		`pub(in crate::elements) static VALUES: &[Entry] = &[\n${rows(runs.values)}];\n`,
		`pub(in crate::elements) static REFERENCES: &[(Text, Text)] = &[\n${rows(runs.references)}];\n`,
		packed.strings('pub(in crate::elements)'),
	].join('\n');
	const directory = path.join(root, 'crates/languages/svelte/editor/src/elements/vendor');
	mkdirSync(directory, { recursive: true });
	writeFileSync(path.join(directory, 'data.rs'), header + '\n' + body);
}
