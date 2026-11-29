import { createHash } from 'node:crypto';
import { parse } from 'svelte/compiler';
import type { Task } from '../types.ts';
import { type Position, withDocument } from './language-server.ts';

interface Node {
	type: string;
	start: number;
	end: number;
	name?: string;
	data?: string;
	attributes?: Node[];
	value?: true | Node | Node[];
	[key: string]: unknown;
}

/**
 * Where an editor asks for a hover: in each element's name and end tag, at each attribute and in
 * its quoted text value, and after the `&` of each character reference, as Svelte's parser places
 * them.
 */
function asked(text: string): number[] {
	// The parser leaves out a leading U+FEFF, and its offsets with it.
	const shift = text.startsWith('\uFEFF') ? 1 : 0;
	const source = text.slice(shift);
	const ast = parse(source, { modern: true }) as unknown as Record<string, unknown>;
	const offsets = new Set<number>();
	const references = (node: Node): void => {
		const raw = source.slice(node.start, node.end);
		for (const match of raw.matchAll(/&[a-zA-Z0-9]/g)) offsets.add(node.start + match.index + 1);
	};
	const tag = (node: Node, name: string): void => {
		offsets.add(node.start + 1);
		for (const attribute of node.attributes ?? []) {
			if (attribute.type === 'SpreadAttribute' || attribute.type === 'AttachTag') continue;
			offsets.add(attribute.start);
			const value = attribute.value;
			if (!Array.isArray(value)) continue;
			const [only] = value;
			const quote = only && source[only.start - 1];
			if (value.length === 1 && only?.type === 'Text' && (quote === '"' || quote === "'")) {
				offsets.add(only.start);
			}
		}
		const end = /<\/([^\s>]+)\s*>$/.exec(source.slice(node.start, node.end));
		if (end && end[1] === name) offsets.add(node.end - end[0].length + 2);
	};
	const visit = (value: unknown): void => {
		if (Array.isArray(value)) return value.forEach(visit);
		if (!value || typeof value !== 'object') return;
		const node = value as Node;
		if (node.type === 'Text') references(node);
		if (typeof node.name === 'string' && Array.isArray(node.attributes)) tag(node, node.name);
		for (const [key, child] of Object.entries(node)) {
			// The scripts' programs hold no markup.
			if (key !== 'content' || node.type !== 'Script') visit(child);
		}
	};
	visit(ast.fragment);
	for (const [key, name] of [
		['module', 'script'],
		['instance', 'script'],
		['css', 'style'],
	]) {
		const script = ast[key!] as Node | null;
		if (!script) continue;
		tag(script, name!);
		visit(script.attributes);
	}
	return [...offsets].map((offset) => offset + shift).toSorted((a, b) => a - b);
}

const at = (position: Position): string => `${position.line}:${position.character}`;

/**
 * Each hover the server shows at the asked offsets, by where it was asked and the text it covers,
 * with the sha256 of its contents: the documentation of one element is many times its markup.
 */
const task: Task = {
	id: 'svelte.hover',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	run(unit, src) {
		const offsets = asked(src);
		const lines = withDocument(unit.path, src, (html, opened) =>
			offsets.flatMap((offset) => {
				const position = opened.positionAt(offset);
				const hover = html.doHover(opened, position);
				if (!hover) return [];
				const [kind, value] =
					typeof hover.contents === 'string'
						? ['text', hover.contents]
						: [hover.contents.kind, hover.contents.value];
				const hash = createHash('sha256').update(value).digest('hex').slice(0, 16);
				const { start, end } = hover.range;
				return [`${at(position)} ${at(start)}-${at(end)} ${kind} ${hash}\n`];
			}),
		);
		return { hover: { text: lines.join(''), ext: 'hover.txt', compare: 'text' } };
	},
};
export default task;
