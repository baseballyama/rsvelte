// `oracle lint-cases [--update]`: write ESLint's verdict for the lint crate's own rule cases
// (crates/languages/svelte/lint/tests/cases), which follow eslint-plugin-svelte's fixture layout:
// `<rule>/{valid,invalid}/…/<name>-input.svelte` (or a module, `<name>-input.svelte.js`,
// `<name>-input.cjs`, …), options in `<name>-config.json` or `_config.json`, the reports in
// `<name>-errors.yaml` and the fixed code, when a fix changes it, in `<name>-output.svelte`. As upstream's runner does, a missing file is written and an existing one
// is kept unless --update; a valid case must report nothing and an invalid one something. A case in
// tests/cases_deviations.json keeps the crate's answer where ESLint's is an upstream bug: it is never
// written, and it fails once ESLint agrees on both the reports and the fixed code.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { parseArgs } from 'node:util';
import type { Linter as LinterType } from 'eslint';
import { ORACLE_DIR } from './paths.ts';
import { LINT_CWD, lintCwdProblem } from './tasks/eslint.ts';

const ROOT = path.resolve(import.meta.dirname, '../../crates/languages/svelte/lint/tests/cases');
const DEVIATIONS = path.resolve(ROOT, '../cases_deviations.json');

const sibling = (input: string, name: string) => input.replace(/(input|\+.+)(?:\.[a-z]+)+$/u, name);

type Fix = { range: [number, number]; text: string };

// upstream's applySuggestion: the code with one suggestion applied.
const applySuggestion = (code: string, { range, text }: Fix) =>
	`${code.slice(0, range[0])}${text}${code.slice(range[1])}`;

// upstream's applyFixes (tests/utils/source-code-fixer.ts): one pass in range order that skips a
// fix overlapping the one before it.
function applyFixes(code: string, fixes: Fix[]): string {
	let output = '';
	let last = Number.NEGATIVE_INFINITY;
	const sorted = fixes.toSorted((a, b) => a.range[0] - b.range[0] || a.range[1] - b.range[1]);
	for (const { range, text } of sorted) {
		if (last >= range[0] || range[0] > range[1]) continue;
		output += code.slice(Math.max(0, last), Math.max(0, range[0])) + text;
		last = range[1];
	}
	return output + code.slice(Math.max(0, last));
}

// upstream's fileNameSuffix: `.svelte.js` and `.svelte.ts` count as one extension.
const suffix = (name: string) => /\.svelte\.[jt]s$/u.exec(name)?.[0] ?? path.extname(name);

// upstream's listupInput, as the crate's harness reads it: a component or a module.
function inputs(directory: string): string[] {
	return fs.readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
		if (entry.name.startsWith('_')) return [];
		const file = path.join(directory, entry.name);
		const base = entry.name.slice(0, entry.name.length - suffix(entry.name).length);
		if (base.endsWith('input') || base.startsWith('+')) return [file];
		return entry.isDirectory() ? inputs(file) : [];
	});
}

// What eslint-plugin-svelte's configs give svelte-eslint-parser: components and runes modules.
const svelteFile = (input: string) => /\.svelte(?:\.[jt]s)?$/u.test(input);

/** The language options of a Svelte file, with the packages `require` resolves. */
export const svelteLanguageOptions = (require: NodeJS.Require) =>
	({
		globals: require('globals').browser,
		ecmaVersion: 'latest',
		sourceType: 'module',
		parser: require('svelte-eslint-parser'),
		parserOptions: { parser: { ts: '@typescript-eslint/parser', js: 'espree' } },
	}) satisfies LinterType.LanguageOptions;

function options(input: string): unknown[] {
	const file = [sibling(input, 'config.json'), path.join(path.dirname(input), '_config.json')].find(
		(f) => fs.existsSync(f),
	);
	if (!file) return [];
	const config = JSON.parse(fs.readFileSync(file, 'utf8'));
	const keys = Object.keys(config).filter((k) => k !== 'options');
	if (keys.length) throw new Error(`${file}: only options are supported, not ${keys.join(', ')}`);
	return config.options ?? [];
}

// A rule is a directory with `valid/` or `invalid/`, possibly under a prefix (`@typescript-eslint/`).
function rules(directory: string): string[] {
	if (['valid', 'invalid'].some((kind) => fs.existsSync(path.join(directory, kind))))
		return [path.relative(ROOT, directory)];
	return fs
		.readdirSync(directory, { withFileTypes: true })
		.filter((entry) => entry.isDirectory())
		.flatMap((entry) => rules(path.join(directory, entry.name)));
}

// The directory between `input` and the rule's directory that holds a `package.json`, if one does.
function projectOf(input: string, rule: string): string | undefined {
	for (let directory = path.dirname(input); directory !== rule; directory = path.dirname(directory))
		if (fs.existsSync(path.join(directory, 'package.json'))) return directory;
	return undefined;
}

// A type-aware rule reads a TypeScript project.
const typedRule = (rule: string) => rule.startsWith('@typescript-eslint/');

// The reports as errors.yaml holds them: upstream's `loadTestCases` keeps a suggestion's `desc`,
// its `messageId` and the code its fix gives.
function reports(messages: LinterType.LintMessage[], text: string) {
	return messages.map((m) => ({
		message: m.message,
		line: m.line,
		column: m.column,
		suggestions: m.suggestions
			? m.suggestions.map((s) => ({
					desc: s.desc,
					messageId: s.messageId,
					output: applySuggestion(text, s.fix),
				}))
			: null,
	}));
}

export async function main(args: string[]): Promise<void> {
	const { values } = parseArgs({ args, options: { update: { type: 'boolean', default: false } } });
	// The parsers load their dependencies from the process's cwd.
	process.chdir(ORACLE_DIR);
	const require = createRequire(path.join(import.meta.dirname, 'package.json'));
	const { Linter } = require('eslint') as typeof import('eslint');
	const plugin = require('eslint-plugin-svelte').default;
	const typescriptParser = require('@typescript-eslint/parser');
	const globals = require('globals');
	const yaml = require('yaml');
	// A case with a project of its own is linted from that project, as ESLint runs in it.
	const linters = new Map<string, LinterType>();
	const linterIn = (cwd: string) => {
		let linter = linters.get(cwd);
		if (!linter) {
			const problem = lintCwdProblem([cwd]);
			if (problem) throw new Error(`lint-cases: ${problem}`);
			linters.set(cwd, (linter = new Linter({ cwd })));
		}
		return linter;
	};
	const deviations = new Map<string, string>(
		Object.entries(JSON.parse(fs.readFileSync(DEVIATIONS, 'utf8'))),
	);
	// Type-aware rules read a strict TypeScript project that holds the input as its only file.
	const project = fs.mkdtempSync(path.join(os.tmpdir(), 'rsvelte-lint-cases-'));
	fs.symlinkSync(
		path.join(import.meta.dirname, 'node_modules'),
		path.join(project, 'node_modules'),
	);
	fs.writeFileSync(
		path.join(project, 'tsconfig.json'),
		JSON.stringify({ compilerOptions: { strict: true, types: [] }, include: ['*.svelte'] }),
	);
	const projectInput = path.join(project, 'input.svelte');
	const projectLinter = new Linter({ cwd: project });
	let written = 0;
	let cases = 0;
	// In one process, a run with `@typescript-eslint/parser` makes a later espree run fail
	// (`scopeManager.addGlobals is not a function`), so the cases without it run first.
	const ordered = rules(ROOT).toSorted((a, b) => Number(typedRule(a)) - Number(typedRule(b)));
	for (const rule of ordered) {
		const typed = typedRule(rule);
		for (const kind of ['valid', 'invalid'] as const) {
			const directory = path.join(ROOT, rule, kind);
			if (!fs.existsSync(directory)) continue;
			for (const input of inputs(directory)) {
				cases++;
				const text = fs.readFileSync(input, 'utf8');
				const ruleConfig: LinterType.RulesRecord = {
					[`svelte/${rule}`]: ['error', ...options(input)],
				};
				let messages: LinterType.LintMessage[];
				if (typed) {
					fs.writeFileSync(projectInput, text);
					messages = projectLinter.verify(
						text,
						[
							...plugin.configs.base,
							{
								files: ['**/*.svelte'],
								languageOptions: {
									parserOptions: {
										parser: typescriptParser,
										extraFileExtensions: ['.svelte'],
										project: path.join(project, 'tsconfig.json'),
										tsconfigRootDir: project,
										svelteFeatures: { runes: true },
									},
								},
								rules: ruleConfig,
							},
						],
						{ filename: projectInput },
					);
				} else {
					// upstream's writeFixtures, without a TypeScript project. A case with a project of its own
					// is read where it is, as the crate's test reads it; another takes the path that
					// upstream's runner gives its fixtures, in the linter's cwd as `lintUnit` explains.
					const own = projectOf(input, path.join(ROOT, rule));
					messages = linterIn(own ?? LINT_CWD).verify(
						text,
						{
							files: ['**'],
							plugins: { svelte: plugin },
							rules: ruleConfig,
							// A plain module keeps ESLint's own source type for its extension (`**/*.cjs` is
							// CommonJS), as in a project that uses eslint-plugin-svelte's configs.
							languageOptions: svelteFile(input)
								? svelteLanguageOptions(require)
								: {
										globals: globals.browser,
										ecmaVersion: 'latest',
										...(/\.[cm]?ts$/u.test(input) ? { parser: typescriptParser } : {}),
									},
						},
						own ? input : path.join(LINT_CWD, 'tests/fixtures/rules', path.relative(ROOT, input)),
					);
				}
				const fatal = messages.find((m) => m.fatal);
				if (fatal) throw new Error(`${input}: ${fatal.message}`);
				const relative = path.relative(ROOT, input);
				const errors = sibling(input, 'errors.yaml');
				const output = sibling(input, `output${suffix(input)}`);
				// The harness reads a missing output as the input: the rule must not fix.
				const fixed = plugin.rules[rule].meta?.fixable
					? applyFixes(
							text,
							messages.flatMap((m) => (m.fix ? [m.fix] : [])),
						)
					: text;
				if (deviations.delete(relative)) {
					const kept = fs.existsSync(errors) ? fs.readFileSync(errors, 'utf8') : yaml.stringify([]);
					const keptOutput = fs.existsSync(output) ? fs.readFileSync(output, 'utf8') : text;
					if (
						yaml.stringify(yaml.parse(kept)) === yaml.stringify(reports(messages, text)) &&
						keptOutput === fixed
					)
						throw new Error(`${relative} is listed as a deviation, but ESLint agrees`);
					continue;
				}
				if (kind === 'valid') {
					if (messages.length)
						throw new Error(`${relative} is valid but reports ${messages.length}`);
					continue;
				}
				if (!messages.length) throw new Error(`${relative} is invalid but reports nothing`);
				if (!fs.existsSync(errors) || values.update) {
					const report = reports(messages, text);
					fs.writeFileSync(errors, yaml.stringify(report));
					written++;
				}
				if (fixed === text) {
					if (fs.existsSync(output)) throw new Error(`${relative} has an output, but no fix`);
				} else if (!fs.existsSync(output) || values.update) {
					fs.writeFileSync(output, fixed);
					written++;
				}
			}
		}
	}
	if (!cases) throw new Error(`no cases under ${ROOT}`);
	for (const relative of deviations.keys())
		throw new Error(`${relative} is listed as a deviation, but is not a case`);
	console.log(`${cases} cases, ${written} files written`);
}
