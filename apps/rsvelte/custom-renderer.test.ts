// The `experimental.customRenderer` option against svelte/compiler. RSVELTE_BINDING names the built
// addon; crates/hosts/node's test builds it and runs this file.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { parse } from 'acorn';
import * as official from 'svelte/compiler';

import * as rsvelte from '@rsvelte/rsvelte/compiler';

type Compiler = Pick<typeof official, 'compile' | 'compileModule'>;

/** What each construct whose output or checks depend on the renderer compiles from. */
const COMPONENTS = [
	'<p class="a">hi &amp; you {x}</p>',
	'<Text>static</Text><text>{x}</text><text>{Math.random()}</text>',
	'<!-- c -->{#if a}<b/>{:else}<c>1</c>{/if}',
	'<pre>\n a\n</pre><textarea>\n{x}b</textarea><textarea value="a">b</textarea>',
	'<select value={x}><option value="1"><b>r</b></option><option>{x}</option></select>',
	'<select {...x} defaultValue={1}><option value={x}>a</option></select>',
	'<input value={x} checked muted autofocus defaultValue="1"><input {...x} is="a-b">',
	'<x-y is="z" a={x} b="1" class={x}/><selectedcontent/>',
	'<button onclick={() => x} onfoo={x} className="a" readonly={x} xlink:href={x}>k</button>',
	'<template><p>x</p></template><foo:bar a:b="1" on/>',
	'<svg viewBox="0"><path strokeWidth={x}/><a>x</a></svg>',
	'<math><mi>x</mi></math>',
	'{#snippet s(a)}<b>{a}</b>{/snippet}{@render s(1)}{@render x?.()}',
	'<ul>{#each x as y (y)}<li>{y}</li>{/each}</ul><p><div>x</div></p><tr>x</tr>',
	'<script>import C from "c"</script><C a={1}>text</C><C --a="b"/><C let:x>{x}</C>',
	'<svelte:element this={x} a="1" onclick={x}>x</svelte:element>',
	'<script>let { a } = $props(); let e = $state()</script><p bind:this={e} use:x>{a}</p>',
	'<p>x</p><style>p{color:red}</style>',
	'<svelte:options customElement="x-y"/><p>x</p><style>p{color:red}</style>',
	'<svelte:options customRenderer="own"/><p>x</p>',
	'<svelte:options customRenderer={null}/><p>x</p>',
	'<svelte:options customRenderer={""}/><p>x</p>',
	'<div><script></script><style></style><script/></div>',
	'text only',
	'',
	// What a custom renderer does not have.
	'<svelte:head><title>x</title></svelte:head>',
	'<svelte:window onclick={x}/>',
	'<svelte:document/>',
	'<svelte:body/>',
	'{@html x}',
	'<p on:click={x}/>',
	'<script>import C from "c"</script><C on:click={x}/>',
	'<p transition:x/>',
	'<p in:x/>',
	'<p out:x/>',
	'{#each x as y (y)}<p animate:x/>{/each}',
	'<input bind:value={x}>',
	'<svelte:options css="injected"/><p>x</p><style>p{color:red}</style>',
];

/** What a compile gives: the program without positions, or the error. */
function outcome(run: () => official.CompileResult) {
	try {
		const { js, css, warnings } = run();
		const program = parse(js.code, { ecmaVersion: 'latest', sourceType: 'module' });
		return JSON.stringify(
			[program, css?.code, warnings.map((w) => [w.code, w.message, w.position])],
			(key, value) => (['start', 'end', 'raw'].includes(key) ? undefined : value),
		);
	} catch (error: any) {
		const { code, message, filename, position } = error;
		return JSON.stringify([code, message, filename, position]);
	}
}

function assertSame(source: string, options: object) {
	const [ours, theirs] = [rsvelte as Compiler, official].map((compiler) =>
		outcome(() =>
			compiler.compile(source, { filename: 'src/App.svelte', runes: true, ...options }),
		),
	);
	assert.equal(ours, theirs, `${JSON.stringify(options)} ${source}`);
}

test('each construct compiles for a custom renderer as svelte compiles it', () => {
	const variants = [
		{},
		{ dev: true },
		{ dev: true, hmr: true },
		{ generate: 'server' },
		{ css: 'injected' },
		{ preserveWhitespace: true },
	];
	for (const customRenderer of [true, 'renderer', '', undefined]) {
		for (const variant of variants) {
			const options = { ...variant, experimental: { customRenderer } };
			for (const component of COMPONENTS) assertSame(component, options);
		}
	}
	for (const component of COMPONENTS) {
		assertSame(component, { experimental: { async: true, customRenderer: 'renderer' } });
	}
});

/** Components that set options themselves, and what stops their compile at each stage. */
const SETTING = [
	'customRenderer="own"',
	'customRenderer={null}',
	'css="injected"',
	'runes',
	'css="injected" customRenderer="own" runes',
].flatMap((options) =>
	[
		'<p/><style>p{a:b}</style>',
		'<p on:click/><style>p{a:b}</style>',
		'<p bind:nope={x}/>',
		'<script>let $a = 1</script>',
		'<p>{',
	].map((rest) => `<svelte:options ${options}/>${rest}`),
);

/** What a compile asks its option functions, in order, and gives, when `failing` throws. */
function calls(compiler: Compiler, source: string, failing?: string) {
	const asked: unknown[] = [];
	const answer = (name: string, value: any) => (given: any) => {
		const { hash: _, ...values } = given;
		asked.push([name, values]);
		if (name === failing) throw new Error(`${name} failed`);
		return value;
	};
	const result = outcome(() =>
		compiler.compile(source, {
			filename: '/app/src/App.svelte',
			rootDir: '/app',
			runes: answer('runes', true),
			css: answer('css', 'external'),
			cssHash: answer('cssHash', 'hashed'),
			experimental: { customRenderer: answer('customRenderer', 'renderer') },
		}),
	);
	return { asked, result };
}

const byName = ({ filename }: { filename: string }) =>
	filename.endsWith('Scene.svelte') ? 'renderer' : null;

test('a function gives the renderer of each component, as svelte asks it', () => {
	const failing = ['<p>{', '<script>let a = $foo()</script>'];
	for (const component of [...COMPONENTS, ...failing, ...SETTING]) {
		for (const thrower of [undefined, 'runes', 'css', 'customRenderer', 'cssHash']) {
			assert.deepEqual(
				calls(rsvelte as Compiler, component, thrower),
				calls(official, component, thrower),
				`${thrower} ${component}`,
			);
		}
	}
	for (const filename of ['Scene.svelte', 'App.svelte']) {
		assertSame('<Mesh Size="1">{x}</Mesh>', {
			filename,
			experimental: { customRenderer: byName },
		});
	}
});

test('a value svelte refuses for customRenderer gives the official error', () => {
	const invalid = [false, null, 1, {}, './r.js', '..', '.\\r', () => undefined, () => 1];
	for (const customRenderer of [...invalid, '.r', '...', '@scope/r', '/abs/r.js']) {
		assertSame('<p>a</p>', { experimental: { customRenderer } });
		const [ours, theirs] = [rsvelte as Compiler, official].map((compiler) =>
			outcome(() =>
				compiler.compileModule('export const a = 1;', {
					filename: 'a.svelte.js',
					experimental: { customRenderer } as object,
				}),
			),
		);
		assert.equal(ours, theirs, `module ${String(customRenderer)}`);
	}
});
