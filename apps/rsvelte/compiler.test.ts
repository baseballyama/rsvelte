// rsvelte/compiler returns what svelte/compiler returns. RSVELTE_BINDING names the built addon;
// crates/hosts/node's test builds it and runs this file.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { once } from 'node:events';
import { test } from 'node:test';
import { Worker } from 'node:worker_threads';

import { TraceMap, originalPositionFor } from '@jridgewell/trace-mapping';
import { parse } from 'acorn';
import * as official from 'svelte/compiler';

import * as rsvelte from '@rsvelte/rsvelte/compiler';

const COMPONENT = `<script>
	let count = $state(0);
	let unused = 1;
</script>

<button onclick={() => count++}>{count}</button>
<img src="a.png">

<style>
	button { color: red; }
	.missing { color: blue; }
</style>
`;

/** The program without positions: the corpus compares the code as an AST, not as text. */
function ast(code: string) {
	return JSON.stringify(
		parse(code, { ecmaVersion: 'latest', sourceType: 'module' }),
		(key, value) => (key === 'start' || key === 'end' || key === 'raw' ? undefined : value),
	);
}

/** The fields a caller reads from a warning or an error. */
function fields(diagnostic: any) {
	const { code, message, filename, position, start, end, frame } = diagnostic;
	return { code, message, filename, position, start, end, frame };
}

test('a component compiles to the official code, stylesheet and warnings', () => {
	for (const generate of ['client', 'server'] as const) {
		const options = { filename: 'src/App.svelte', generate };
		const ours = rsvelte.compile(COMPONENT, options);
		const theirs = official.compile(COMPONENT, options);
		assert.equal(ast(ours.js.code), ast(theirs.js.code));
		assert.equal(ours.css?.code, theirs.css?.code);
		assert.deepEqual(ours.warnings.map(fields), theirs.warnings.map(fields));
		assert.equal(ours.js.map.version, 3);
		assert.equal(String(ours.js.map), JSON.stringify(ours.js.map));
	}
});

test("css: 'injected' puts the stylesheet in the module, as the official compiler does", () => {
	for (const generate of ['client', 'server'] as const) {
		for (const dev of [false, true]) {
			const options = { filename: 'src/App.svelte', generate, dev, css: 'injected' } as const;
			const ours = rsvelte.compile(COMPONENT, options);
			const theirs = official.compile(COMPONENT, options);
			assert.equal(ast(ours.js.code), ast(theirs.js.code), `${generate} dev=${dev}`);
			assert.equal(ours.css, null);
			assert.equal(theirs.css, null);
		}
	}
});

test('a function for css gets the filename and decides as the official compiler does', () => {
	for (const value of ['injected', 'external'] as const) {
		const asked: string[] = [];
		const css = ({ filename }: { filename: string }) => (asked.push(filename), value);
		const options = { filename: `${process.cwd()}/src/App.svelte`, css };
		const ours = rsvelte.compile(COMPONENT, options);
		const theirs = official.compile(COMPONENT, options);
		assert.equal(ast(ours.js.code), ast(theirs.js.code), value);
		assert.equal(ours.css?.code, theirs.css?.code);
		assert.deepEqual(asked, [options.filename, options.filename]);
	}
});

const STYLE = '<style>\n\tp { color: red; }\n</style>\n';
const PROPS = '<script>\n\tlet { a, b: c = true, d = $bindable(1) } = $props();\n';

const CUSTOM_ELEMENTS = [
	COMPONENT,
	`${PROPS}\texport function go() {}\n\t$host().focus();\n</script>\n<slot name="x" /><slot />{a}{c}{d}\n${STYLE}`,
	'<script>let props = $props();</script><p>{props.a}</p>',
	'<script>let { a, ...rest } = $props();</script><p {...rest}>{a}</p>',
	'<script lang="ts">let props: { a: number } = $props();</script><p>{props.a}</p>',
	'<script>let { a } = $props();</script><slot />{@render a()}',
	`<svelte:options customElement="x-a" />\n${PROPS}</script>\n<p>{a}{c}{d}</p>\n${STYLE}`,
	`<svelte:options customElement={{ shadow: 'none', props: { a: { reflect: true } } }} />\n${PROPS}</script>\n<p>{a}{c}{d}</p>\n`,
	'<svelte:options customElement={null} />\n<script>let props = $props();</script>\n<slot />{props.a}',
];

test('customElement makes each component the custom element svelte makes', () => {
	for (const source of CUSTOM_ELEMENTS) {
		for (const generate of ['client', 'server'] as const) {
			for (const customElement of [true, false, () => true, () => false]) {
				for (const more of [{}, { dev: true }, { hmr: true }, { css: 'injected' }] as const) {
					const options = { filename: 'src/App.svelte', generate, customElement, ...more };
					const label = `${source}\n${generate} ${customElement} ${JSON.stringify(more)}`;
					const read = (compiler: typeof official) => {
						try {
							const { js, css, warnings } = compiler.compile(source, options);
							return { code: ast(js.code), css: css?.code, warnings: warnings.map(fields) };
						} catch (error) {
							return fields(error);
						}
					};
					assert.deepEqual(read(rsvelte), read(official), label);
				}
			}
		}
	}
});

test('cssHash gets what svelte gives it and names the classes', () => {
	const cases = [
		{ filename: 'src/Button-group.svelte' },
		{ filename: `${process.cwd()}/src/index.svelte`, dev: true },
		{ filename: 'src/é.svelte', generate: 'server' },
		{},
	] as const;
	for (const options of cases) {
		const compiled = (compiler: typeof official) => {
			const asked: unknown[] = [];
			const cssHash = ({ hash, ...input }: any) => {
				asked.push(input);
				return `é-${hash(input.css + input.name + '\r😀')}`;
			};
			const { js, css } = compiler.compile(COMPONENT, { ...options, cssHash });
			compiler.compile('<p>a</p>', { ...options, cssHash });
			return { asked, code: ast(js.code), css: css?.code };
		};
		assert.deepEqual(compiled(rsvelte), compiled(official));
	}
});

test('cssHash may return the class names svelte takes, and what it throws is thrown', () => {
	for (const name of [
		'--',
		'-a',
		'_',
		'é',
		'😀',
		'-é',
		'a-1',
		'',
		'-',
		'-1',
		'1a',
		'a b',
		'a.b',
		1,
	]) {
		const options = { filename: `${process.cwd()}/src/A.svelte`, cssHash: () => name };
		const takes = (compiler: typeof official) => {
			try {
				return compiler.compile(COMPONENT, invalid(options)).css?.code;
			} catch (error) {
				return [fields(error), String(error)];
			}
		};
		assert.deepEqual(takes(rsvelte), takes(official), String(name));
	}
	const error = new TypeError('mine');
	const cssHash = () => {
		throw error;
	};
	assert.equal(
		thrown(() => rsvelte.compile(COMPONENT, { cssHash })),
		error,
	);
});

test('a value svelte refuses for customElement or cssHash gives the official error', () => {
	for (const value of [
		{ customElement: 'x-a' },
		{ customElement: null },
		{ customElement: () => undefined },
		{ cssHash: 'a' },
		{ cssHash: null },
	]) {
		for (const name of [
			{},
			{ filename: 'src\\A.svelte' },
			{ filename: `${process.cwd()}/A.svelte` },
		]) {
			const options = invalid({ ...value, ...name });
			const ours = thrown(() => rsvelte.compile(COMPONENT, options));
			const theirs = thrown(() => official.compile(COMPONENT, options));
			assert.deepEqual(fields(ours), fields(theirs));
			assert.equal(String(ours), String(theirs));
		}
	}
});

/** Compiles past the size at which the compiler moves to a stack of its own. */
function compileLarge(compiler: { compile: (source: string, options: object) => any }) {
	const source = `<script>let x = 1;</script>${'<p class="a">{x}</p>'.repeat(4000)}<style>p { color: red }</style>`;
	const options = { filename: 'A.svelte', cssHash: ({ hash, css }: any) => `h-${hash(css)}` };
	return compiler.compile(source, options).css.code;
}

test('cssHash runs on the stack of its thread, however large the component is', async () => {
	assert.equal(compileLarge(rsvelte), compileLarge(official));
	const worker = new Worker(
		`import { parentPort } from 'node:worker_threads';
		import * as rsvelte from '@rsvelte/rsvelte/compiler';
		${compileLarge}
		parentPort.postMessage(compileLarge(rsvelte));`,
		{ eval: true, execArgv: ['--input-type=module'] },
	);
	const [code] = await once(worker, 'message');
	assert.equal(code, compileLarge(official));
});

test('a function for runes gets the filename, as the official compiler asks it', () => {
	for (const answer of [true, undefined]) {
		const asked: string[] = [];
		const runes = ({ filename }: { filename: string }) => (asked.push(filename), answer);
		const options = { filename: `${process.cwd()}/src/App.svelte`, runes };
		const ours = rsvelte.compile(COMPONENT, options);
		const theirs = official.compile(COMPONENT, options);
		assert.equal(ast(ours.js.code), ast(theirs.js.code), String(answer));
		assert.deepEqual(asked, [options.filename, options.filename]);
	}
});

test('the filename and rootDir name the component, its classes and its reports as svelte does', () => {
	const cwd = process.cwd();
	const names = [
		{ filename: `${cwd}/foo/index.svelte` },
		{ filename: `${cwd}/index.svelte` },
		{ filename: '/root/foo/index.svelte', rootDir: '/root/foo' },
		{ filename: '/root/foo/index.svelte', rootDir: '/root' },
		{ filename: '/root/foo/index.svelte', rootDir: '/rootx' },
		{ filename: '/elsewhere/App.svelte', rootDir: '/project' },
		{ filename: 'src\\lib\\A.svelte' },
		{ filename: 'C:\\a\\b/c\\index.svelte', rootDir: '/project' },
		{ filename: 'C:\\root\\foo\\index.svelte', rootDir: 'C:\\root\\foo' },
		{ filename: 'C:/root/foo/App.svelte', rootDir: 'C:\\root' },
	];
	for (const name of names) {
		for (const dev of [false, true]) {
			const options = { ...name, dev };
			const label = JSON.stringify(options);
			const ours = rsvelte.compile(COMPONENT, options);
			const theirs = official.compile(COMPONENT, options);
			assert.equal(ast(ours.js.code), ast(theirs.js.code), label);
			assert.equal(ours.css?.code, theirs.css?.code, label);
			assert.deepEqual(ours.warnings.map(fields), theirs.warnings.map(fields), label);
			// An error svelte raises as it parses, as it reads the scopes, and after.
			for (const source of [
				'<div></p>',
				'<script>let $a = 1;</script>',
				'<script>$state(1);</script>',
			]) {
				const named = (compiler: typeof official) => {
					const { code, filename } = thrown(() => compiler.compile(source, options));
					return { code, filename };
				};
				assert.deepEqual(named(rsvelte), named(official), `${label} ${source}`);
			}
		}
	}
});

test('the option functions are asked as far as svelte gets', () => {
	for (const source of [
		COMPONENT,
		'<p>{</p>',
		'<script>console.log($$b);</script>',
		'<svelte:options css="injected" runes /><p>a</p><style>p { color: red }</style>',
		'<script lang="ts">enum E { A }</script>',
		'<script>$host();</script><style>p { color: red }</style>',
	]) {
		const asked = (compiler: typeof official) => {
			const calls: string[] = [];
			const options = {
				filename: 'App.svelte',
				runes: () => (calls.push('runes'), true),
				customElement: () => (calls.push('customElement'), true),
				css: () => (calls.push('css'), 'external' as const),
				cssHash: () => (calls.push('cssHash'), 'a'),
			};
			try {
				compiler.compile(source, options);
			} catch {}
			return calls;
		};
		assert.deepEqual(asked(rsvelte), asked(official), source);
	}
});

test('a module compiles to the official code', () => {
	const source = 'let count = $state(0);\nexport function increment() {\n\tcount++;\n}\n';
	const options = { filename: 'src/count.svelte.js' };
	assert.equal(
		ast(rsvelte.compileModule(source, options).js.code),
		ast(official.compileModule(source, options).js.code),
	);
});

/** What `compile` throws. */
function thrown(compile: () => unknown) {
	try {
		compile();
	} catch (error) {
		return error as any;
	}
	assert.fail('it compiles');
}

// A Svelte error, since a JavaScript syntax error carries oxc's words and position.
test('an error is thrown as the official CompileError', () => {
	const source = '<div>\n\t</p>\n</div>\n';
	const ours = thrown(() => rsvelte.compile(source, { filename: 'Broken.svelte' }));
	const theirs = thrown(() => official.compile(source, { filename: 'Broken.svelte' }));
	assert.equal(ours.name, 'CompileError');
	assert.ok(ours instanceof Error);
	assert.deepEqual(fields(ours), fields(theirs));
	assert.equal(String(ours), String(theirs));
});

test('positions count UTF-16 code units, as the official ones do', () => {
	// "é" is 2 UTF-8 bytes and 1 UTF-16 code unit; "😀" is 4 and 2.
	const source = 'é😀\n</p>\n';
	assert.deepEqual(
		fields(thrown(() => rsvelte.compile(source, {}))),
		fields(thrown(() => official.compile(source, {}))),
	);
});

test('warningFilter drops the warnings it rejects', () => {
	const options = {
		filename: 'App.svelte',
		warningFilter: (w: any) => w.code !== 'a11y_missing_attribute',
	};
	assert.deepEqual(
		rsvelte.compile(COMPONENT, options).warnings.map((w) => w.code),
		official.compile(COMPONENT, options).warnings.map((w) => w.code),
	);
});

test('experimental.async compiles `await` to the official code, and is off by default', () => {
	const component = `<script>
	import { load } from './data.js';
	const data = await load();
</script>

{#each await load(data) as item}<p>{await item}</p>{/each}
`;
	const module = 'export async function f(x) { for await (const y of x) await y; }';
	assert.throws(() => rsvelte.compile(component, {}), { code: 'experimental_async' });
	for (const generate of ['client', 'server'] as const) {
		for (const dev of [false, true]) {
			const options = { filename: 'src/App.svelte', generate, dev, experimental: { async: true } };
			assert.equal(
				ast(rsvelte.compile(component, options).js.code),
				ast(official.compile(component, options).js.code),
				`${generate} dev=${dev}`,
			);
			assert.equal(
				ast(rsvelte.compileModule(module, options).js.code),
				ast(official.compileModule(module, options).js.code),
				`module ${generate} dev=${dev}`,
			);
		}
	}
});

/** Options the official types refuse too. */
const invalid = (options: object) => options as never;

test('an option this compiler does not take throws, and its default is taken', () => {
	assert.throws(() => rsvelte.compile('', invalid({ css: 'none' })), /"external" or "injected"/);
	assert.throws(
		() => rsvelte.compile('', { outputFilename: 'App.js' }),
		/does not take the option `outputFilename`/,
	);
	assert.throws(() => rsvelte.compile('', invalid({ generate: 'ssr' })), /"client" or "server"/);
	assert.throws(() => rsvelte.compile('', { generate: false }), /`generate: false`/);
	assert.throws(
		() => rsvelte.compileModule('', invalid({ preserveWhitespace: true })),
		/does not take the option `preserveWhitespace`/,
	);
	assert.throws(
		() => rsvelte.compile('', invalid({ experimental: { customRenderer: true } })),
		/does not take the option `experimental.customRenderer`/,
	);
	assert.throws(
		() => rsvelte.compileModule('', invalid({ experimental: { async: 1 } })),
		/takes `experimental.async` only as a boolean/,
	);
	const built = rsvelte.compile('<p>a</p>', {
		css: 'external',
		dev: false,
		experimental: { async: false },
		hmr: false,
		runes: undefined,
	});
	assert.match(built.js.code, /from_html/);
});

test('a development build names its file below the working directory, and hmr wraps it', () => {
	const filename = `${process.cwd()}/src/App.svelte`;
	const { code } = rsvelte.compile(COMPONENT, { filename, dev: true, hmr: true }).js;
	assert.match(code, /App\[\$\.FILENAME\] = ['"]src\/App\.svelte['"]/);
	assert.match(code, /App = \$\.hmr\(App\)/);
	const server = rsvelte.compile(COMPONENT, { filename, generate: 'server', dev: true }).js.code;
	assert.match(server, /\$\.push_element\(/);
	const module = rsvelte.compileModule('export const a = $state({});\n', { dev: true }).js.code;
	assert.match(module, /\$\.tag_proxy\(/);
});

test('VERSION names the svelte whose output it reproduces', () => {
	assert.equal(rsvelte.VERSION, official.VERSION);
});

/** The fields of a source map other than its mappings, which differ with the printer. */
function described({ version, file, sources, sourcesContent, names }: any) {
	return { version, file, sources, sourcesContent, names };
}

test('the source map names the file and carries the source, as the official one does', () => {
	const filename = `${process.cwd()}/src/App.svelte`;
	assert.deepEqual(
		described(rsvelte.compile(COMPONENT, { filename }).js.map),
		described(official.compile(COMPONENT, { filename }).js.map),
	);
	const module = 'export const a = $state(1);\n';
	const options = { filename: `${process.cwd()}/src/a.svelte.js` };
	assert.deepEqual(
		described(rsvelte.compileModule(module, options).js.map),
		described(official.compileModule(module, options).js.map),
	);
});

test("a preprocessor's map is merged under the compiler's, as the official one merges it", () => {
	// The preprocessor dropped the first line, so each line came from the one below it.
	const lines = COMPONENT.split('\n').length;
	const map = { version: 3, names: [], mappings: Array(lines).fill('AACA').join(';') };
	const filename = `${process.cwd()}/src/App.svelte`;
	for (const sourcemap of [
		{ ...map, sources: ['App.svelte'] },
		JSON.stringify({ ...map, sources: [''] }),
	]) {
		const traced = (compiled: { js: { code: string; map: any } }) => {
			const at = compiled.js.code.indexOf('count = ');
			const before = compiled.js.code.slice(0, at).split('\n');
			const generated = { line: before.length, column: before.at(-1)!.length };
			return {
				...described(compiled.js.map),
				at: originalPositionFor(new TraceMap(compiled.js.map), generated),
			};
		};
		const ours = traced(rsvelte.compile(COMPONENT, { filename, sourcemap: sourcemap as never }));
		const theirs = traced(official.compile(COMPONENT, { filename, sourcemap: sourcemap as never }));
		assert.deepEqual(ours, theirs);
		assert.equal(ours.at.line, 3);
	}
});

test("the stylesheet's source map is the official one", () => {
	const lines = COMPONENT.split('\n').length;
	const preprocessed = {
		version: 3,
		names: [],
		sources: [''],
		mappings: Array(lines).fill('AACA').join(';'),
	};
	for (const options of [
		{ filename: `${process.cwd()}/src/App.svelte` },
		{ filename: 'App.svelte', dev: true },
		{ filename: 'App.svelte', generate: 'server' },
		{ filename: 'App.svelte', sourcemap: preprocessed },
	] as const) {
		const ours = rsvelte.compile(COMPONENT, options).css!.map;
		const theirs = official.compile(COMPONENT, options as never).css!.map;
		assert.deepEqual({ ...ours }, { ...theirs });
		assert.equal(String(ours), String(theirs));
		assert.equal(ours.toUrl(), theirs.toUrl());
	}
});

test('parse returns the modern AST, with the values JSON cannot hold', () => {
	const source = `<script lang="ts">\n\t// a comment\n\tlet big = 10n, re = /a/g;\n</script>\n\n<p class:on={big}>{re}</p>\n`;
	// A copy drops acorn's classes, which the AST's shape does not depend on.
	assert.deepEqual(
		structuredClone(rsvelte.parse(source, { modern: true })),
		structuredClone(official.parse(source, { modern: true })),
	);
});

test('parse throws the official error, and refuses what it does not support', () => {
	const official_error = (() => {
		try {
			official.parse('<p>{</p>', { modern: true });
		} catch (error) {
			return error as { code: string; position: number[] };
		}
	})();
	assert.throws(
		() => rsvelte.parse('<p>{</p>', { modern: true }),
		(error: any) =>
			error.code === official_error?.code &&
			String(error.position) === String(official_error?.position),
	);
	assert.throws(() => rsvelte.parse('<p></p>'), /modern AST only/);
});

test('the loose parser reads a component being typed as the official one does', () => {
	const source = '<p>{a.}</p>';
	assert.throws(() => rsvelte.parse(source, { modern: true }));
	assert.deepEqual(
		structuredClone(rsvelte.parse(source, { modern: true, loose: true })),
		structuredClone(official.parse(source, { modern: true, loose: true })),
	);
});

test('the official compiler loads only for what this one does not reimplement', () => {
	const script = `
		import { registerHooks } from 'node:module';
		const loaded = [];
		registerHooks({
			load(url, context, next) {
				if (/svelte\\/(src\\/)?compiler\\/index\\.js$/.test(url)) loaded.push(url);
				return next(url, context);
			},
		});
		const { compile, parseCss } = await import('@rsvelte/rsvelte/compiler');
		compile('<p>a</p>', { filename: 'App.svelte' });
		const before = loaded.length;
		parseCss('p { color: red }');
		console.log(JSON.stringify([before, loaded.length]));`;
	const run = spawnSync(process.execPath, ['--input-type=module', '--eval', script], {
		cwd: import.meta.dirname,
		encoding: 'utf8',
	});
	assert.deepEqual(JSON.parse(run.stdout || 'null'), [0, 1], run.stderr);
});

test('what this compiler does not reimplement is the official one', async () => {
	const css = 'p { color: red }';
	assert.deepEqual(rsvelte.parseCss(css), official.parseCss(css));
	const tree = official.parse(COMPONENT, { modern: true });
	assert.equal(rsvelte.print(tree).code, official.print(tree).code);
	assert.deepEqual(rsvelte.migrate('<slot />'), official.migrate('<slot />'));
	const { code } = await rsvelte.preprocess('<p>a</p>', { markup: () => ({ code: '<b>a</b>' }) });
	assert.equal(code, '<b>a</b>');
	assert.throws(() => rsvelte.walk(), /no longer exports/);
});
