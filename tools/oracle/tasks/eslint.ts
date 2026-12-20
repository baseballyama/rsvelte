import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import type { Linter } from 'eslint';
import { builtinRules } from 'eslint/use-at-your-own-risk';
import { ORACLE_DIR } from '../paths.ts';
import type { Artifact } from '../types.ts';

/** The core rules `@eslint/js`'s `configs.recommended` lists, sorted: what a project starts from.
 * Every core rule would make the expected output mostly rules rsvelte will never have. */
export const CORE_RECOMMENDED: Record<string, Linter.RuleEntry> = Object.fromEntries(
	[...builtinRules]
		.filter(([, rule]) => !rule.meta?.deprecated && rule.meta?.docs?.recommended)
		.map(([id]) => [id, 'error'] as const)
		.toSorted(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
);

const severity = (e: Linter.RuleEntry): unknown => (Array.isArray(e) ? e[0] : e);

/** The rules a configuration turns on, in the order ESLint runs them (first mention wins). */
export function enabledRules(config: Linter.Config[]): string[] {
	const rules = new Map<string, Linter.RuleEntry>();
	for (const c of config)
		for (const [id, e] of Object.entries(c.rules ?? {})) rules.set(id, e as Linter.RuleEntry);
	return [...rules]
		.filter(([, e]) => !['off', 0].includes(severity(e) as string | number))
		.map(([id]) => id);
}

/**
 * The names `config` declares as global variables through `languageOptions.globals`, sorted; a
 * later entry overrides an earlier one, and `"off"` removes the name. ESLint's builtins are apart.
 */
export function declaredGlobals(config: Linter.Config[]): string[] {
	const globals = new Map<string, unknown>();
	for (const c of config)
		for (const [name, value] of Object.entries(c.languageOptions?.globals ?? {}))
			globals.set(name, value);
	return [...globals]
		.filter(([, value]) => value !== 'off')
		.map(([name]) => name)
		.toSorted();
}

/**
 * `lint.txt`, one finding per line in ESLint's order, with ESLint's positions (1-based line and
 * UTF-16 column): `<line>:<column> <end line>:<end column> <rule> <message as a JSON string>`, with
 * `-` for no end and for no rule (a fatal parse error). The rules that ran go to oracles.json.
 */
function lintArtifacts(messages: Linter.LintMessage[]): Record<string, Artifact> {
	const text = messages
		.map((m) => {
			const end = m.endLine === undefined ? '-' : `${m.endLine}:${m.endColumn}`;
			return `${m.line}:${m.column} ${end} ${m.ruleId ?? '-'} ${JSON.stringify(m.message)}\n`;
		})
		.join('');
	return { findings: { text, ext: 'lint.txt', compare: 'lint' } };
}

/**
 * The linters' cwd: an empty directory, as in a project that installs none of the packages
 * eslint-plugin-svelte loads from it. rsvelte follows that project: `valid-compile` compiles the
 * script as written, not as typescript transpiles it, and drops a style in another language.
 */
export const LINT_CWD = path.join(os.tmpdir(), 'rsvelte-lint-oracle');
fs.mkdirSync(LINT_CWD, { recursive: true });

/**
 * `linter`'s findings on the unit as a file in `LINT_CWD`, each rule renamed by `ruleName`. A plugin resolves a relative name against
 * the process's cwd and prints it relative to the linter's, so the name is absolute; ESLint's own
 * error prints it as given, so the error drops the directory.
 */
export function lintUnit(
	linter: Linter,
	config: Linter.Config[],
	unit: { path: string },
	src: string,
	ruleName: (rule: string) => string = (rule) => rule,
): Record<string, Artifact> {
	try {
		const messages = linter.verify(src, config, { filename: path.join(LINT_CWD, unit.path) });
		for (const m of messages) if (m.ruleId) m.ruleId = ruleName(m.ruleId);
		return lintArtifacts(messages);
	} catch (e) {
		if (e instanceof Error) e.message = e.message.replaceAll(`${LINT_CWD}${path.sep}`, '');
		throw e;
	}
}

// What the plugins load from the linter's cwd.
const LINTER_CWD_MODULES = ['typescript', 'sass', 'less', 'stylus', '@babel/core'];
// What the parsers and eslint-plugin-vue load from the process's cwd, the oracle's package, which
// declares none of them.
const PROCESS_CWD_MODULES = [
	'eslint-scope',
	'espree',
	'@stylistic/eslint-plugin',
	'@stylistic/eslint-plugin-ts',
	'@stylistic/eslint-plugin-js',
];

function resolvable(dir: string, names: string[]): string[] {
	const require = createRequire(path.join(dir, '__placeholder__.js'));
	return names.filter((name) => {
		try {
			require.resolve(name);
			return true;
		} catch {
			return false;
		}
	});
}

/**
 * Why a lint oracle would not give the expected output here, if it would not: the process's cwd is
 * not `processCwd`, or a module the plugins load from a cwd resolves from it, as from the
 * node_modules of a checkout this one sits inside.
 */
export function lintCwdProblem(
	linterCwds: string[] = [LINT_CWD],
	processCwd: string = ORACLE_DIR,
): string | undefined {
	if (process.cwd() !== processCwd) return `the cwd is not ${processCwd}`;
	const found = [
		...resolvable(processCwd, PROCESS_CWD_MODULES).map((name) => `${name} from ${processCwd}`),
		...linterCwds.flatMap((dir) =>
			resolvable(dir, LINTER_CWD_MODULES).map((name) => `${name} from ${dir}`),
		),
	];
	if (found.length === 0) return undefined;
	return `${found.join(', ')} resolves, which the linters would load`;
}
