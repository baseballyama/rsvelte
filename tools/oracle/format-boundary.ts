// Components at the edge of what prettier-plugin-svelte reads, so the corpus judges which parts the
// formatter formats, keeps as written or fails on: `node format-boundary.ts <test262 checkout>`.
// The plugin reads each part with another parser (Babel, typescript-estree, Svelte's acorn), and
// a real project almost never holds what one of them throws on. Each cell puts one payload in one
// place; the official output is the verdict.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { CORPUS } from './paths.ts';

/** Where the cells go. */
export const OUT = path.join(CORPUS, '_own', 'format-boundary');
/** test262's commit, the one `conformance.ts` reads. */
const TEST262 = '4db99ac4dc8924279ae07ed3246385924e878519';
/** The negative syntax tests taken from each directory of test262's `test/language`. */
const PER_DIRECTORY = 4;
const MAX_BYTES = 4096;

/** A line the formatter changes, so a kept script differs from a formatted one. */
const LOOSE = 'let   loose =  1';

/** Where a payload goes: a script, read by the plugin as JavaScript or TypeScript, or the
 * template, read by Svelte's parser. */
const PLACES: Record<string, (body: string) => string> = {
	script: (s) => `<script>\n${s}\n${LOOSE}\n</script>\n\n<p>{loose}</p>\n`,
	module: (s) => `<script module>\n${s}\n${LOOSE}\n</script>\n\n<p>{loose}</p>\n`,
	ts: (s) => `<script lang="ts">\n${s}\n${LOOSE}\n</script>\n\n<p>{loose}</p>\n`,
	// Svelte leaves a script inside an element to the plugin, which formats it as a top-level one.
	head: (s) => `<svelte:head>\n<script>\n${s}\n${LOOSE}\n</script>\n</svelte:head>\n`,
	'if': (s) => `{#if loose}\n<script>\n${s}\n${LOOSE}\n</script>\n{/if}\n`,
	// A statement in the template, inside a function Svelte's acorn reads.
	template: (s) => `<script>\n${LOOSE}\n</script>\n\n<p>{(() => {\n${s}\n})()}</p>\n`,
	'template-ts': (s) =>
		`<script lang="ts">\n${LOOSE}\n</script>\n\n<p>{(() => {\n${s}\n})()}</p>\n`,
};

/** Characters a parser may or may not read as whitespace or a line break. */
const CHARACTERS: Record<string, string> = {
	'tab': '\t',
	'vt': '\v',
	'ff': '\f',
	'nel': '\u0085',
	'nbsp': ' ',
	'ogham': ' ',
	'mvs': '᠎',
	'en-quad': ' ',
	'hair': ' ',
	'zwsp': '​',
	'zwnj': '‌',
	'zwj': '‍',
	'ls': ' ',
	'ps': ' ',
	'nnbsp': ' ',
	'mmsp': ' ',
	'wj': '⁠',
	'ideographic': '　',
	'bom': '﻿',
};

/** Where a character goes in a script or a statement: `$` stands for it. */
const CONTEXTS: Record<string, string> = {
	'between-tokens': 'let a$= 1;',
	'statement-start': '$let b = 1;',
	'in-name': 'let c$d = 1;',
	'string': 'let e = "$";',
	'template-literal': 'let f = `$`;',
	'regexp': 'let g = /$/;',
	'line-comment': '// $\nlet h = 1;',
	'block-comment': '/* $ */ let i = 1;',
	'block-comment-lines': '/**\n * $a\n * b\n */\nlet j = 1;',
	'jsx-attribute': 'let k = <div $/>;',
	'jsx-text': 'let l = <div>$</div>;',
};

/** Shapes one of the parsers throws on and another reads, by name. */
const SHAPES: Record<string, string> = {
	'arguments-field': 'class A { x = arguments }',
	'arguments-accessor': 'class A { accessor x = arguments }',
	'arguments-assigned-field': 'class A { x = (arguments = 1) }',
	'arguments-static-block': 'class A { static { arguments; } }',
	'arguments-arrow-static-block': 'class A { static { (() => arguments); } }',
	'arguments-var-static-block': 'class A { static { var arguments; } }',
	'arguments-function-static-block': 'class A { static { function arguments() {} } }',
	'arguments-generator-static-block': 'class A { static { function* arguments() {} } }',
	'arguments-function-expression-static-block': 'class A { static { (function arguments() {}); } }',
	'arguments-function-field': 'class A { x = function arguments() {} }',
	'arguments-computed-key': 'function f() { class A { x = class { [arguments]() {} } } }',
	'arguments-parameter-static-block': 'class A { static { function g(a = arguments) {} } }',
	'arguments-class-expression': '(class { static { () => arguments } });',
	'namespace': 'namespace N {}',
	'function-and-namespace': 'function N() {}\nnamespace N {}',
	'class-and-namespace': 'class N {}\nnamespace N {}',
	'var-and-function': 'var f;\nfunction f() {}',
	'declare-and-let': 'declare function f(): void;\nlet f;',
	'import-require': "import a = require('a');",
	'unterminated-comment': '/* abc',
	'octal': 'let o = 010;',
	'octal-escape': 'let o = "\\01";',
	'function-as-body': 'if (a) function f() {}',
	'async-function-as-body': 'if (a) async function f() {}',
	'assert-clause': "import j from './j.json' assert { type: 'json' };",
	'override-without-extends': 'class A { override x = 1 }',
	'super-outside': 'super.x;',
	'super-in-function': 'function f() { super.x; }',
	'private-twice': 'class A { #a; #a; }',
	'let-twice': 'let a;\nlet a;',
	'await-top-level': 'await 1;',
	'yield-name': 'let yield = 1;',
	'eval-binding': 'let eval = 1;',
	'with': 'with (a) {}',
	'delete-name': 'delete a;',
	'html-comment': '<!-- a\nlet b = 1;',
	'label-twice': 'a: a: ;',
	'return-top-level': 'return;',
	'new-target': 'new.target;',
	'enum': 'enum E { A }',
	'type-assertion': 'let t = <string>u;',
	'decorator': '@d class A {}',
	'abstract-class': 'abstract class A {}',
	'non-null': 'let n = a!;',
	'satisfies': 'let s = a satisfies B;',
	'generic-arrow': 'let g = <T,>(t: T) => t;',
	'unparsed': 'let = ;',
	'rest-trailing-comma': 'function f(...a,) {}\nlet [...b,] = c;\nlet { ...d, } = c;',
	'rest-initializer': 'function f(...a = 1) {}',
	'rest-not-last-parameter': 'function f(...a, b) {}',
	'rest-not-last-pattern': 'let [...a, b] = c;',
	'spread-import': 'import(...a);',
};

/** The test262 tests whose expected result is a syntax error, by their path under `test/language`. */
function negativeTests(root: string): Map<string, string> {
	const dir = path.join(root, 'test', 'language');
	const byDirectory = new Map<string, string[]>();
	for (const file of fs.globSync('**/*.js', { cwd: dir }).toSorted()) {
		if (file.includes('_FIXTURE')) continue;
		const text = fs.readFileSync(path.join(dir, file), 'utf8');
		if (Buffer.byteLength(text) > MAX_BYTES || !/^\s*phase:\s*parse/m.test(text)) continue;
		// A script's body ends at the first `</script`, as in HTML.
		if (/<\/script/i.test(text)) continue;
		const parent = path.dirname(file);
		byDirectory.set(parent, [...(byDirectory.get(parent) ?? []), file]);
	}
	const out = new Map<string, string>();
	for (const tests of byDirectory.values()) {
		const step = Math.max(1, Math.floor(tests.length / PER_DIRECTORY));
		for (let i = 0, n = 0; i < tests.length && n < PER_DIRECTORY; i += step, n++) {
			out.set(tests[i]!, fs.readFileSync(path.join(dir, tests[i]!), 'utf8'));
		}
	}
	return out;
}

/** Every cell, by its path under `OUT`. */
export function cells(test262: Map<string, string>): Map<string, string> {
	const out = new Map<string, string>();
	const put = (file: string, text: string) => {
		// A character that ends the script's or the tag's text early makes no boundary cell.
		out.set(file, text);
	};
	for (const [name, character] of Object.entries(CHARACTERS)) {
		for (const [context, template] of Object.entries(CONTEXTS)) {
			const body = template.replaceAll('$', character);
			for (const [place, wrap] of Object.entries(PLACES)) {
				if (context.startsWith('jsx') && place.startsWith('template')) continue;
				put(`characters/${name}/${context}/${place}.svelte`, wrap(body));
			}
		}
		// An expression tag that holds the character, as Svelte's parser reads it.
		put(`characters/${name}/expression-tag.svelte`, `<p>{a${character}+ 1}</p>\n`);
		put(`characters/${name}/expression-tag-comment.svelte`, `<p>{a /* ${character} */}</p>\n`);
		// The plugin formats a JSON script with Prettier's JSON parser.
		put(
			`characters/${name}/json.svelte`,
			`<script type="application/ld+json">\n{"a"${character}:   1}\n</script>\n`,
		);
		put(
			`characters/${name}/expression-tag-ts.svelte`,
			`<script lang="ts">\n${LOOSE}\n</script>\n\n<p>{a${character}+ 1}</p>\n`,
		);
	}
	for (const [name, body] of Object.entries(SHAPES)) {
		for (const [place, wrap] of Object.entries(PLACES)) {
			put(`shapes/${name}/${place}.svelte`, wrap(body));
		}
	}
	for (const [file, text] of test262) {
		const base = file.replace(/\.js$/, '');
		// Babel and typescript-estree read the scripts; Svelte's acorn reads the template.
		for (const place of ['script', 'ts', 'template']) {
			put(`test262/${base}/${place}.svelte`, PLACES[place]!(text));
		}
	}
	return out;
}

if (import.meta.main) {
	const [root, out = OUT] = process.argv.slice(2);
	if (!root) throw new Error('usage: node format-boundary.ts <test262 checkout> [out]');
	const head = execFileSync('git', ['-C', root, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
	if (head !== TEST262) throw new Error(`the checkout is at ${head}, not ${TEST262}`);
	fs.rmSync(out, { recursive: true, force: true });
	const made = cells(negativeTests(root));
	for (const [file, text] of made) {
		fs.mkdirSync(path.dirname(path.join(out, file)), { recursive: true });
		fs.writeFileSync(path.join(out, file), text);
	}
	fs.copyFileSync(path.join(root, 'LICENSE'), path.join(out, 'LICENSE'));
	console.log(`${made.size} cells`);
}
