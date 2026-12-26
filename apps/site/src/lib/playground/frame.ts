// The document of the preview: a sandboxed frame without the site's origin. It receives the linked
// modules in a message, turns them into blob URLs behind an import map, and mounts the project.

import { ENTRY } from './project.ts';
import { fileAddress } from './link.ts';

/** The code at each address, and the address of each bare name, such as `svelte/store`. */
export type FrameInput = { modules: Record<string, string>; names: Record<string, string> };

const LEVELS = ['log', 'info', 'warn', 'error', 'debug'] as const;
export type Level = (typeof LEVELS)[number];
export type FrameMessage =
	| { kind: 'loaded' }
	| { kind: 'mounted' }
	| { kind: 'failure'; message: string }
	| { kind: 'console'; level: Level; text: string }
	/** The entries up to the matching `groupEnd` belong to the group. */
	| { kind: 'group'; collapsed: boolean; text: string }
	| { kind: 'groupEnd' }
	| { kind: 'clear' };

/* oxlint-disable unicorn/consistent-function-scoping -- the frame gets only the text of `run` */
// The frame gets this function's text, so it must not use anything declared outside it.
function run(entryCode: string, levels: readonly Level[]) {
	const send = (message: FrameMessage) => parent.postMessage(message, '*');

	function show(value: unknown, depth = 0): string {
		if (typeof value === 'string') return depth ? JSON.stringify(value) : value;
		if (typeof value === 'bigint') return `${value}n`;
		if (typeof value === 'function') return `ƒ ${value.name || 'anonymous'}()`;
		if (typeof value !== 'object' || value === null) return String(value);
		if (value instanceof Error)
			return value.stack?.includes(value.message)
				? `${value.name}: ${value.message}`
				: String(value);
		if (value instanceof Element) return `<${value.localName}>`;
		if (value instanceof Date) return value.toISOString();
		const name = value.constructor?.name ?? '';
		if (depth > 3) return Array.isArray(value) ? '[…]' : '{…}';
		const list = (items: string[], open: string, close: string) => {
			const shown = items.length > 100 ? [...items.slice(0, 100), '…'] : items;
			const line = shown.join(', ');
			if (!shown.length) return open + close;
			if (line.length < 72 && !line.includes('\n')) return `${open} ${line} ${close}`;
			const indent = '  '.repeat(depth + 1);
			return `${open}\n${indent}${shown.join(`,\n${indent}`)}\n${'  '.repeat(depth)}${close}`;
		};
		if (Array.isArray(value))
			return list(
				value.map((item) => show(item, depth + 1)),
				'[',
				']',
			);
		if (value instanceof Map)
			return `Map ${list(
				[...value].map(([key, item]) => `${show(key, depth + 1)} => ${show(item, depth + 1)}`),
				'{',
				'}',
			)}`;
		if (value instanceof Set)
			return `Set ${list(
				[...value].map((item) => show(item, depth + 1)),
				'{',
				'}',
			)}`;
		const entries = Object.entries(value).map(([key, item]) => `${key}: ${show(item, depth + 1)}`);
		return (name && name !== 'Object' ? `${name} ` : '') + list(entries, '{', '}');
	}

	function text(values: unknown[]) {
		return values
			.map((value) => {
				try {
					return show(value);
				} catch {
					return '[unreadable value]';
				}
			})
			.join(' ');
	}

	for (const level of levels) {
		const original = console[level];
		console[level] = (...values: unknown[]) => {
			original.apply(console, values);
			send({ kind: 'console', level, text: text(values) });
		};
	}
	console.dir = console.table = (value: unknown) => console.log(value);
	for (const name of ['group', 'groupCollapsed'] as const)
		console[name] = (...values: unknown[]) =>
			send({ kind: 'group', collapsed: name === 'groupCollapsed', text: text(values) });
	console.groupEnd = () => send({ kind: 'groupEnd' });
	console.clear = () => send({ kind: 'clear' });

	addEventListener('error', (event) => {
		send({ kind: 'failure', message: event.error ? text([event.error]) : event.message });
	});
	addEventListener('unhandledrejection', (event) => {
		send({ kind: 'failure', message: text([event.reason]) });
	});
	// A link would replace the preview with another page.
	addEventListener('click', (event) => {
		const link = event.target instanceof Element && event.target.closest('a');
		if (!link || event.defaultPrevented || link.target === '_blank') return;
		const address = link.getAttribute('href');
		if (address === null || address.startsWith('#')) return;
		event.preventDefault();
		if (/^https?:/.test(address)) open(address, '_blank', 'noopener');
	});

	addEventListener(
		'message',
		({ data }: MessageEvent<FrameInput>) => {
			const imports: Record<string, string> = {};
			for (const [address, code] of Object.entries(data.modules))
				imports[address] = URL.createObjectURL(new Blob([code], { type: 'text/javascript' }));
			for (const [name, address] of Object.entries(data.names)) imports[name] = imports[address]!;
			const map = document.createElement('script');
			map.type = 'importmap';
			map.textContent = JSON.stringify({ imports });
			const entry = document.createElement('script');
			entry.type = 'module';
			entry.textContent = entryCode;
			entry.addEventListener('error', () =>
				send({
					kind: 'failure',
					message: 'An imported module did not load. Check the package names and your connection.',
				}),
			);
			addEventListener('playground-mounted', () => send({ kind: 'mounted' }), { once: true });
			document.head.append(map, entry);
		},
		{ once: true },
	);
	send({ kind: 'loaded' });
}

/* oxlint-enable unicorn/consistent-function-scoping */

const mount = `import { flushSync, mount } from 'svelte';
import App from ${JSON.stringify(fileAddress(ENTRY))};
mount(App, { target: document.body });
flushSync();
dispatchEvent(new Event('playground-mounted'));`;

// `<` inside a string literal, so no text can close the script element.
const literal = (value: unknown) => JSON.stringify(value).replaceAll('<', '\\u003c');

export const frameDocument = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Preview</title>
<style>
:root { color-scheme: light dark; font-family: system-ui, sans-serif; line-height: 1.5; }
body { margin: 0; padding: 1.25rem; }
button, input, select, textarea { font: inherit; }
</style>
<script>(${run})(${literal(mount)}, ${literal(LEVELS)})</script>
</head>
<body></body>
</html>`;
