import assert from 'node:assert/strict';
import { copyFileSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

import { Packed, rows } from './packed.ts';

type Schema = { name: string; attributes?: { name: string; value?: string }[] };
type Lookup<K, V> = { keys(): K[]; get(key: K): V | undefined; entries(): [K, V][] };
type Role = { abstract: boolean; props: object; requiredProps: object };
type Property = { type: string; values?: unknown[] };

const version = (installed: string): string =>
	JSON.parse(readFileSync(path.join(installed, 'package.json'), 'utf8')).version;

// Every vendored name is a word, so it needs no escape.
const word = (text: string): string => {
	assert.match(text, /^[\w:-]*$/);
	return text;
};

const string = (text: string): string => `"${word(text)}"`;

// A table that is a run of one flat table, wrapped in the type that reads it.
const constant = (name: string, type: string, run: string): string =>
	`pub(super) const ${name}: ${type} = ${type}(${run});\n`;

const record = (value: unknown): [string, string[]][] =>
	Object.entries(value as Record<string, string[]>);

const map = (value: unknown): [string, string][] => [...(value as Map<string, string>)];

// `oracle warnings`: vendor the warning codes `svelte-ignore` accepts and the a11y tables that
// Svelte derives from aria-query and axobject-query, from the svelte this package installs.
export async function main(): Promise<void> {
	const require = createRequire(path.join(import.meta.dirname, 'package.json'));
	const root = fileURLToPath(new URL('../../', import.meta.url));
	const directory = path.join(root, 'crates/languages/svelte/semantic/src/warnings/vendor');
	const svelte = path.dirname(realpathSync(require.resolve('svelte/package.json')));
	const from = createRequire(path.join(svelte, 'package.json'));
	const aria = path.dirname(from.resolve('aria-query/package.json'));
	const axobject = path.dirname(from.resolve('axobject-query/package.json'));
	const load = (file: string): Promise<Record<string, unknown>> =>
		import(pathToFileURL(path.join(svelte, 'src', file)).href);

	const warnings = await load('compiler/warnings.js');
	const constants = await load('constants.js');
	// `extract_svelte_ignore` accepts exactly this concatenation.
	const codes = [
		...(warnings.codes as string[]),
		...(constants.IGNORABLE_RUNTIME_WARNINGS as string[]),
	];
	const a11y = await load('compiler/phases/2-analyze/visitors/shared/a11y/constants.js');
	// The packages `a11y/index.js` reads directly, as the svelte above resolves them.
	const { roles, aria: properties } = from('aria-query') as {
		roles: Lookup<string, Role>;
		aria: Lookup<string, Property>;
	};
	const { AXObjectRoles, elementAXObjects } = from('axobject-query') as {
		AXObjectRoles: Lookup<string, Set<{ name: string }>>;
		elementAXObjects: Lookup<Schema, Set<string>>;
	};
	// `is_semantic_role_element`: each element schema with every role its AX objects map to.
	const semantic: [Schema, string[]][] = elementAXObjects
		.entries()
		.map(([schema, objects]) => [
			schema,
			[...objects].flatMap((object) => [...(AXObjectRoles.get(object) ?? [])].map((r) => r.name)),
		]);

	mkdirSync(directory, { recursive: true });
	writeFileSync(
		path.join(directory, 'codes.rs'),
		`// svelte ${version(svelte)}\n[\n${codes.map((code) => `    ${string(code)},\n`).join('')}]\n`,
	);
	// Every list of names, schema or row is a run of one flat table, so the tables hold no pointers.
	const packed = new Packed();
	const at = (text: string): string => packed.text(word(text));
	const flat = {
		names: [] as string[],
		attributes: [] as string[],
		schemas: [] as string[],
		maps: [] as string[],
		pairs: [] as string[],
	};
	const names = (values: string[]): string => `Names(${packed.run(flat.names, values.map(at))})`;
	const value = (text: string | undefined): string =>
		text === undefined ? 'None' : `Some(${at(text)})`;
	// `match_schema` compares a value only when it is truthy, so an empty one means "present".
	const schema = (item: Schema, truthy: boolean): string => {
		const attributes = (item.attributes ?? []).map(
			(attribute) =>
				`(${at(attribute.name)}, ${value(truthy && !attribute.value ? undefined : attribute.value)})`,
		);
		return `Schema { tag: ${at(item.name)}, attributes: ${packed.run(flat.attributes, attributes)} }`;
	};
	const list = (name: string, values: string[]): string =>
		`pub(super) const ${name}: Names = ${names(values)};\n`;
	const schemas = (name: string, values: Schema[]): string =>
		constant(
			name,
			'Schemas',
			packed.run(
				flat.schemas,
				values.map((item) => schema(item, true)),
			),
		);
	// One row per entry, for a map from a name to names.
	const lists = (name: string, entries: [string, string[]][]): string =>
		constant(
			name,
			'Map',
			packed.run(
				flat.maps,
				entries.map(([key, values]) => `(${at(key)}, ${names(values)})`),
			),
		);
	const pairs = (name: string, entries: [string, string][]): string =>
		constant(
			name,
			'Pairs',
			packed.run(
				flat.pairs,
				entries.map(([key, other]) => `(${at(key)}, ${at(other)})`),
			),
		);
	const tables = [
		list('INTERACTIVE_ROLES', a11y.interactive_roles as string[]),
		schemas('INTERACTIVE_ELEMENT_ROLES', a11y.interactive_element_role_schemas as Schema[]),
		schemas('NON_INTERACTIVE_ELEMENT_ROLES', a11y.non_interactive_element_role_schemas as Schema[]),
		schemas(
			'INTERACTIVE_ELEMENT_AX_OBJECTS',
			a11y.interactive_element_ax_object_schemas as Schema[],
		),
		schemas(
			'NON_INTERACTIVE_ELEMENT_AX_OBJECTS',
			a11y.non_interactive_element_ax_object_schemas as Schema[],
		),
		list('NON_INTERACTIVE_ROLES', a11y.non_interactive_roles as string[]),
		list('ARIA_ROLES', a11y.aria_roles as string[]),
		list('ABSTRACT_ROLES', a11y.abstract_roles as string[]),
		list('PRESENTATION_ROLES', a11y.presentation_roles as string[]),
		list('ARIA_ATTRIBUTES', a11y.aria_attributes as string[]),
		list('INVISIBLE_ELEMENTS', a11y.invisible_elements as string[]),
		list('DISTRACTING_ELEMENTS', a11y.a11y_distracting_elements as string[]),
		list('REQUIRED_CONTENT', a11y.a11y_required_content as string[]),
		list('LABELABLE', a11y.a11y_labelable as string[]),
		list('INTERACTIVE_HANDLERS', a11y.a11y_interactive_handlers as string[]),
		list(
			'RECOMMENDED_INTERACTIVE_HANDLERS',
			a11y.a11y_recommended_interactive_handlers as string[],
		),
		list('COMBOBOX_IF_LIST', a11y.combobox_if_list as string[]),
		list('ADDRESS_TYPE_TOKENS', a11y.address_type_tokens as string[]),
		list('AUTOFILL_FIELD_NAME_TOKENS', a11y.autofill_field_name_tokens as string[]),
		list('CONTACT_TYPE_TOKENS', a11y.contact_type_tokens as string[]),
		list('AUTOFILL_CONTACT_FIELD_NAME_TOKENS', a11y.autofill_contact_field_name_tokens as string[]),
		lists('REQUIRED_ATTRIBUTES', record(a11y.a11y_required_attributes)),
		lists(
			'NON_INTERACTIVE_ELEMENT_TO_INTERACTIVE_ROLE_EXCEPTIONS',
			record(a11y.a11y_non_interactive_element_to_interactive_role_exceptions),
		),
		pairs('IMPLICIT_SEMANTICS', map(a11y.a11y_implicit_semantics)),
		pairs('NESTED_IMPLICIT_SEMANTICS', map(a11y.a11y_nested_implicit_semantics)),
		pairs('MENUITEM_TYPE_TO_IMPLICIT_ROLE', map(a11y.menuitem_type_to_implicit_role)),
		pairs('INPUT_TYPE_TO_IMPLICIT_ROLE', map(a11y.input_type_to_implicit_role)),
		'/// aria-query `roles`: each role with its `props` and `requiredProps` keys.\n' +
			`pub(super) static ROLES: &[(Text, Names, Names)] = &[\n${rows(
				roles
					.entries()
					.map(
						([name, role]) =>
							`(${at(name)}, ${names(Object.keys(role.props))}, ${names(Object.keys(role.requiredProps))})`,
					),
			)}];\n`,
		'/// aria-query `aria`: each property with its type and allowed values.\n' +
			`pub(super) static PROPERTIES: &[(Text, Text, Names)] = &[\n${rows(
				properties
					.entries()
					.map(
						([name, property]) =>
							`(${at(name)}, ${at(property.type)}, ${names((property.values ?? []).map(String))})`,
					),
			)}];\n`,
		"/// axobject-query `elementAXObjects` with the roles of each schema's AX objects.\n" +
			`pub(super) static SEMANTIC_ROLE_ELEMENTS: &[(Schema, Names)] = &[\n${rows(
				semantic.map(([item, roleNames]) => `(${schema(item, false)}, ${names(roleNames)})`),
			)}];\n`,
	];
	writeFileSync(
		path.join(directory, 'a11y.rs'),
		[
			`// svelte ${version(svelte)}, aria-query ${version(aria)}, axobject-query ${version(axobject)}\n`,
			...tables,
			`pub(super) static NAMES: &[Text] = &[\n${rows(flat.names)}];\n`,
			`pub(super) static ATTRIBUTES: &[(Text, Option<Text>)] = &[\n${rows(flat.attributes)}];\n`,
			`pub(super) static SCHEMAS: &[Schema] = &[\n${rows(flat.schemas)}];\n`,
			`pub(super) static MAPS: &[(Text, Names)] = &[\n${rows(flat.maps)}];\n`,
			`pub(super) static PAIRS: &[(Text, Text)] = &[\n${rows(flat.pairs)}];\n`,
			packed.strings('pub(super)'),
		].join('\n'),
	);
	copyFileSync(path.join(svelte, 'LICENSE.md'), path.join(directory, 'LICENSE.svelte.md'));
	copyFileSync(path.join(aria, 'LICENSE'), path.join(directory, 'LICENSE.aria-query.md'));
	copyFileSync(path.join(axobject, 'LICENSE'), path.join(directory, 'LICENSE.axobject-query.md'));
	writeFileSync(
		path.join(directory, 'README.md'),
		[
			'Data printed from the MIT-licensed Svelte compiler. `codes.rs` lists the warning codes',
			'`svelte-ignore` accepts (`compiler/warnings.js` `codes`, then `IGNORABLE_RUNTIME_WARNINGS`).',
			'`a11y.rs` holds the tables `a11y/constants.js` derives from the Apache-2.0-licensed',
			'aria-query and axobject-query. The first line of each file names the versions, which a test',
			'compares with `tools/oracle/package.json`.',
			'',
			'Regenerate with `mise exec -- node tools/oracle/oracle.ts warnings`.',
			'',
		].join('\n'),
	);
	console.log(`Wrote ${codes.length} warning codes and the a11y tables`);
}
