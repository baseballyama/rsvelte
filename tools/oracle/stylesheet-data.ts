import { mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Packed, rows } from './packed.ts';

interface Entry {
	name: string;
	description?: string;
	status?: string;
	baseline?: unknown;
	browsers?: string[];
	syntax?: string;
	references?: { name: string; url: string }[];
	relevance?: number;
	restrictions?: string[];
	values?: Entry[];
}

interface Data {
	properties: Entry[];
	atDirectives: Entry[];
	pseudoClasses: Entry[];
	pseudoElements: Entry[];
}

interface Manager {
	getProperties(): Entry[];
	getAtDirectives(): Entry[];
	getPseudoClasses(): Entry[];
	getPseudoElements(): Entry[];
}

type Description = (
	entry: Partial<Entry>,
	markdown: boolean,
) => { kind: string; value: string } | undefined;

const version = (installed: string): string =>
	JSON.parse(readFileSync(path.join(installed, 'package.json'), 'utf8')).version;

const optional = (value: number | undefined): string =>
	value === undefined ? 'None' : `Some(${value})`;

const pairs = (packed: Packed, record: Record<string, string>): string =>
	`&[\n${Object.entries(record)
		.map(([name, text]) => `    (${packed.text(name)}, ${packed.text(text)}),\n`)
		.join('')}]`;

/** The indices of `entries`, by name, for a binary search. */
const order = (entries: Entry[]): string => {
	for (const { name } of entries) {
		if (!/^[\x20-\x7e]+$/.test(name)) throw new Error(`name ${name} is not printable ASCII`);
	}
	const sorted = entries
		.map((entry, index) => ({ name: entry.name, index }))
		.toSorted((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
	return `&[${sorted.map(({ index }) => index).join(', ')}]`;
};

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
	const { CSSDataManager } = load('./lib/umd/languageFacts/dataManager.js') as {
		CSSDataManager: new (options: { customDataProviders: unknown[] }) => Manager;
	};
	const { CSSDataProvider } = load('./lib/umd/languageFacts/dataProvider.js') as {
		CSSDataProvider: new (data: Partial<Data>) => unknown;
	};
	const facts = load('./lib/umd/languageFacts/facts.js') as Record<string, unknown>;
	const { getEntryDescription, BaselineImages } = load('./lib/umd/languageFacts/entry.js') as {
		getEntryDescription: Description;
		BaselineImages: Record<string, string>;
	};
	const { pseudoClass } = createRequire(server + '/')(
		'./dist/src/plugins/css/features/svelte-selectors.js',
	) as { pseudoClass: Entry[] };
	// The custom data the server adds in `plugins/css/service.js`, which a test of the completions
	// at the root of a sheet compares with the server's.
	const manager = new CSSDataManager({
		customDataProviders: [
			new CSSDataProvider({
				pseudoClasses: pseudoClass,
				properties: [
					{
						name: 'vector-effect',
						values: [{ name: 'non-scaling-stroke' }, { name: 'none' }],
						status: 'experimental',
					},
					{
						name: 'print-color-adjust',
						values: [{ name: 'economy' }, { name: 'exact' }],
						status: 'experimental',
					},
				],
			}),
		],
	});
	const images = Object.values(BaselineImages).map((image) => `![Baseline icon](${image})`);
	const describe = (entry: Partial<Entry>, markdown: boolean): string =>
		getEntryDescription(entry, markdown)?.value ?? '';

	const packed = new Packed();
	const at = (value: string): string => packed.text(value);
	// The tables an entry's references, a property's restrictions and its values are runs of.
	const runs = { references: [] as string[], restrictions: [] as string[], values: [] as string[] };
	const run = (table: string[], added: string[]): string => packed.run(table, added);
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
		if (item.description !== undefined && typeof item.description !== 'string')
			throw new Error(`description of ${item.name}`);
		const deprecated = item.status === 'nonstandard' || item.status === 'obsolete';
		if (!item.description) {
			if (describe(item, true) !== '') throw new Error(`documentation of ${item.name}`);
			return `Entry { name: ${at(item.name)}, deprecated: ${deprecated}, warning: None, description: None, baseline: None, syntax: None, references: Run::EMPTY }`;
		}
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
		return `Entry { name: ${at(item.name)}, deprecated: ${deprecated}, warning: ${optional(warning ? text(warning) : undefined)}, description: Some(${text(item.description)}), baseline: ${words === undefined ? 'None' : `Some((${image}, ${text(words)}))`}, syntax: ${optional(item.syntax ? text(item.syntax) : undefined)}, references: ${run(
			runs.references,
			references.map((r) => `(${at(r.name)}, ${at(r.url)})`),
		)} }`;
	};
	const entries = (items: Entry[]): string => items.map((item) => `    ${entry(item)},\n`).join('');
	const property = (item: Entry): string => {
		const relevance =
			typeof item.relevance === 'number' ? Math.min(Math.max(item.relevance, 0), 99) : 50;
		const values = run(runs.values, (item.values ?? []).map(entry));
		const head = entry(item);
		const restrictions = run(runs.restrictions, (item.restrictions ?? []).map(at));
		return `    Property { entry: ${head}, relevance: ${relevance}, restrictions: ${restrictions}, values: ${values} },\n`;
	};
	const properties = manager.getProperties();
	const atRules = manager.getAtDirectives();
	const pseudoClasses = manager.getPseudoClasses();
	const pseudoElements = manager.getPseudoElements();
	if (properties.length < cssData.properties.length) throw new Error('properties');
	const header = `// svelte-language-server ${version(server)}, vscode-css-languageservice ${version(service)}\n`;
	const visible = 'pub(crate) static';
	const record = (name: string): Record<string, string> => facts[name] as Record<string, string>;
	const functions = facts.colorFunctions as {
		label: string;
		func: string;
		insertText: string;
		desc: string;
	}[];
	const propertyRows = properties.map(property).join('');
	const atRuleRows = entries(atRules);
	const pseudoClassRows = entries(pseudoClasses);
	const pseudoElementRows = entries(pseudoElements);
	const textRows = texts.map((t) => `    ${at(t)},\n`).join('');
	const body = [
		'use rsvelte_kernel::source::packed::{Run, Strings, Text};\n\nuse crate::stylesheet::facts::{Entry, Property};\n',
		`${visible} PROPERTIES: &[Property] = &[\n${propertyRows}];\n`,
		`${visible} PROPERTY_ORDER: &[u16] = ${order(properties)};\n`,
		`${visible} AT_RULES: &[Entry] = &[\n${atRuleRows}];\n`,
		`${visible} AT_RULE_ORDER: &[u16] = ${order(atRules)};\n`,
		`${visible} PSEUDO_CLASSES: &[Entry] = &[\n${pseudoClassRows}];\n`,
		`${visible} PSEUDO_ELEMENTS: &[Entry] = &[\n${pseudoElementRows}];\n`,
		`${visible} PSEUDO_ELEMENT_ORDER: &[u16] = ${order(pseudoElements)};\n`,
		`${visible} TEXTS: &[Text] = &[\n${textRows}];\n`,
		`${visible} VALUES: &[Entry] = &[\n${rows(runs.values)}];\n`,
		`${visible} REFERENCES: &[(Text, Text)] = &[\n${rows(runs.references)}];\n`,
		`${visible} RESTRICTIONS: &[Text] = &[\n${rows(runs.restrictions)}];\n`,
		`${visible} BASELINE_IMAGES: &[Text] = &[\n${images.map((t) => `    ${at(t)},\n`).join('')}];\n`,
		`${visible} COLORS: &[(Text, Text)] = ${pairs(packed, record('colors'))};\n`,
		`${visible} COLOR_KEYWORDS: &[(Text, Text)] = ${pairs(packed, record('colorKeywords'))};\n`,
		`${visible} COLOR_FUNCTIONS: &[[Text; 4]] = &[\n${functions.map((f) => `    [${[f.label, f.func, f.insertText, f.desc].map(at).join(', ')}],\n`).join('')}];\n`,
		...(
			[
				['POSITION_KEYWORDS', 'positionKeywords'],
				['REPEAT_STYLE_KEYWORDS', 'repeatStyleKeywords'],
				['LINE_STYLE_KEYWORDS', 'lineStyleKeywords'],
				['BOX_KEYWORDS', 'boxKeywords'],
				['GEOMETRY_BOX_KEYWORDS', 'geometryBoxKeywords'],
				['WIDE_KEYWORDS', 'cssWideKeywords'],
				['WIDE_FUNCTIONS', 'cssWideFunctions'],
				['IMAGE_FUNCTIONS', 'imageFunctions'],
				['TIMING_FUNCTIONS', 'transitionTimingFunctions'],
				['BASIC_SHAPE_FUNCTIONS', 'basicShapeFunctions'],
			] as const
		).map(([rust, js]) => `${visible} ${rust}: &[(Text, Text)] = ${pairs(packed, record(js))};\n`),
		`${visible} LINE_WIDTH_KEYWORDS: &[Text] = ${packed.texts(facts.lineWidthKeywords as string[])};\n`,
		`${visible} UNITS: &[(Text, &[Text])] = &[\n${Object.entries(
			facts.units as Record<string, string[]>,
		)
			.map(([name, units]) => `    (${at(name)}, ${packed.texts(units)}),\n`)
			.join('')}];\n`,
		`${visible} TAG_NAMES: &[Text] = ${packed.texts(facts.html5Tags as string[])};\n`,
		`${visible} SVG_ELEMENTS: &[Text] = ${packed.texts(facts.svgElements as string[])};\n`,
	];
	body.push(packed.strings('pub(crate)'));
	const directory = path.join(root, 'crates/languages/svelte/editor/src/stylesheet/facts/vendor');
	mkdirSync(directory, { recursive: true });
	writeFileSync(path.join(directory, 'data.rs'), header + '\n' + body.join('\n'));
}
