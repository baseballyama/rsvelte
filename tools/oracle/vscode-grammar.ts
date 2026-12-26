// `oracle vscode-grammar <checkout>`: vendor the grammars, language configurations and snippets
// of the official Svelte extension into the rsvelte extension, from a checkout of
// sveltejs/language-tools at the tag of the oracle's svelte-language-server, with the grammar
// snapshot tests that check them. The YAML sources become the JSON that VS Code reads, and the
// Svelte language configuration takes the rules the extension sets in code; every other file is
// copied byte for byte. sveltekit-files.json holds what the extension writes in each SvelteKit file
// it creates, for each kind of project. UPSTREAM.json records the commit.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import ts from 'typescript';

const EXTENSION = 'packages/svelte-vscode';
/** The directories copied whole, from the extension; YAML files among them become JSON. */
const DIRECTORIES = ['syntaxes', 'snippets', 'test/grammar/samples', 'test/grammar/dummy'];
const FILES = ['language-configuration.json', 'language-configuration-start-tag.json'];
/** The functions that write the text of each SvelteKit file the extension creates. */
const KIT_TEMPLATES = 'src/sveltekit/generateFiles/templates';

export async function main(args: string[]): Promise<void> {
	const [checkoutArgument] = args;
	if (!checkoutArgument) throw new Error('usage: oracle vscode-grammar <checkout>');
	const root = path.resolve(import.meta.dirname, '../..');
	const checkout = fs.realpathSync(checkoutArgument);
	const require = createRequire(path.join(import.meta.dirname, 'package.json'));
	const oracle: string = require('svelte-language-server/package.json').version;
	const manifest = path.join(checkout, 'packages/language-server/package.json');
	const checkoutVersion: string = JSON.parse(fs.readFileSync(manifest, 'utf8')).version;
	if (checkoutVersion !== oracle)
		throw new Error(
			`the checkout is svelte-language-server ${checkoutVersion}, the oracle ${oracle}: check out svelte-language-server@${oracle}`,
		);
	// The extension's build:grammar script reads its YAML with js-yaml 3, which accepts flow maps
	// indented less than the strict readers allow.
	const yaml = require('js-yaml') as { safeLoad(text: string): unknown };
	const git = (...argv: string[]) =>
		execFileSync('git', ['-C', checkout, ...argv], { encoding: 'utf8' }).trim();
	const sources = [...DIRECTORIES, ...FILES].map((source) => `${EXTENSION}/${source}`);
	if (git('status', '--porcelain', '--', ...sources, `${EXTENSION}/${KIT_TEMPLATES}`) !== '')
		throw new Error(`${EXTENSION} has local changes in the checkout`);

	const target = path.join(root, 'apps/vscode/upstream');
	fs.rmSync(target, { recursive: true, force: true });
	// Only tracked files: a test run in the checkout leaves built grammars next to their sources.
	// Not the grammar's guide for its developers, which names scripts this repository lacks.
	const files = git('ls-files', '-z', '--', ...sources)
		.split('\0')
		.filter((file) => file !== '' && !file.endsWith('/README.md'));
	for (const file of files) {
		const from = path.join(checkout, file);
		const relative = path.relative(EXTENSION, file);
		fs.mkdirSync(path.dirname(path.join(target, relative)), { recursive: true });
		if (file.endsWith('.src.yaml')) {
			// As the extension's build:grammar script names its output.
			const name = relative.replace(/\.src\.yaml$/, '').replace(/^(.*\/svelte)$/, '$1.tmLanguage');
			const grammar = yaml.safeLoad(fs.readFileSync(from, 'utf8'));
			fs.writeFileSync(
				path.join(target, `${name}.json`),
				JSON.stringify(grammar, null, '\t') + '\n',
			);
		} else if (relative === 'language-configuration.json') {
			const configuration = {
				...JSON.parse(fs.readFileSync(from, 'utf8')),
				...codedRules(checkout),
			};
			fs.writeFileSync(
				path.join(target, relative),
				JSON.stringify(configuration, null, '\t') + '\n',
			);
		} else {
			fs.copyFileSync(from, path.join(target, relative));
		}
	}
	fs.writeFileSync(
		path.join(target, 'sveltekit-files.json'),
		JSON.stringify(await kitFiles(path.join(checkout, EXTENSION, KIT_TEMPLATES)), null, '\t') +
			'\n',
	);
	fs.copyFileSync(path.join(checkout, 'LICENSE'), path.join(target, 'LICENSE'));
	const record = {
		repository: 'https://github.com/sveltejs/language-tools',
		commit: git('rev-parse', 'HEAD'),
		directory: EXTENSION,
		license: 'MIT',
		versions: { 'svelte-language-server': oracle },
	};
	fs.writeFileSync(path.join(target, 'UPSTREAM.json'), JSON.stringify(record, null, '\t') + '\n');
	console.log(
		`copied ${files.length} files from ${record.commit} to ${path.relative(root, target)}`,
	);
}

/**
 * The text each template in `directory` writes, by the template's name and the kind of project:
 * TypeScript, with `satisfies`, with SvelteKit's `PageProps` types and with `$app/state`. Every
 * kind is a runes project, as rsvelte reads only those.
 */
async function kitFiles(directory: string): Promise<Record<string, Record<string, string>>> {
	const jobs: { template: string; kind: string; text: Promise<string> }[] = [];
	for (const file of fs.readdirSync(directory).toSorted()) {
		const { outputText } = ts.transpileModule(fs.readFileSync(path.join(directory, file), 'utf8'), {
			compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
		});
		// A template imports only types, which the transpiled code requires as an empty module.
		const module = { exports: {} as { default?: (config: unknown) => Promise<string> } };
		new Function('exports', 'require', 'module', outputText)(module.exports, () => ({}), module);
		const generate = module.exports.default;
		if (generate === undefined) throw new Error(`${file} exports no template`);
		for (const withTs of [false, true])
			for (const withSatisfies of [false, true])
				for (const withProps of [false, true])
					for (const withAppState of [false, true]) {
						const kind = { withTs, withSatisfies, withRunes: true, withProps, withAppState };
						jobs.push({
							template: file.replace(/\.ts$/, ''),
							kind: Object.entries(kind)
								.filter(([name, on]) => on && name !== 'withRunes')
								.map(([name]) => name)
								.join(','),
							text: generate({ kind }),
						});
					}
	}
	const written = await Promise.all(jobs.map(({ text }) => text));
	const texts: Record<string, Record<string, string>> = {};
	for (const [index, { template, kind }] of jobs.entries())
		(texts[template] ??= {})[kind] = written[index]!;
	return texts;
}

/**
 * The indentation, word and Enter rules the extension passes to `setLanguageConfiguration` in
 * code, in the form a language configuration file declares them.
 */
function codedRules(checkout: string): object {
	const source = (file: string) => fs.readFileSync(path.join(checkout, EXTENSION, file), 'utf8');
	const file = ts.createSourceFile(
		'extension.ts',
		source('src/extension.ts'),
		ts.ScriptTarget.Latest,
		true,
	);
	let literal: string | undefined;
	const visit = (node: ts.Node): void => {
		if (
			ts.isCallExpression(node) &&
			node.expression.getText() === 'languages.setLanguageConfiguration' &&
			node.arguments[0]?.getText() === "'svelte'"
		)
			literal = node.arguments[1]!.getText();
		else ts.forEachChild(node, visit);
	};
	visit(file);
	if (literal === undefined)
		throw new Error("no setLanguageConfiguration('svelte', ...) in the extension");
	const emptyElements = [
		...source('src/html/htmlEmptyTagsShared.ts').matchAll(/^\s*'([a-z]+)',?$/gm),
	].map((m) => m[1]);
	if (emptyElements.length === 0) throw new Error('no EMPTY_ELEMENTS in the extension');
	const indentActions = {
		None: 'none',
		Indent: 'indent',
		IndentOutdent: 'indentOutdent',
		Outdent: 'outdent',
	};
	const rules: unknown = new Function('EMPTY_ELEMENTS', 'IndentAction', `return (${literal});`)(
		emptyElements,
		indentActions,
	);
	// A file spells a RegExp as its source and flags, and an Enter action's `indentAction` as `indent`.
	return JSON.parse(
		JSON.stringify(rules, (_, value: unknown) => {
			if (value instanceof RegExp)
				return value.flags ? { pattern: value.source, flags: value.flags } : value.source;
			if (value !== null && typeof value === 'object' && 'indentAction' in value) {
				const { indentAction, ...rest } = value;
				return { ...rest, indent: indentAction };
			}
			return value;
		}),
	);
}
