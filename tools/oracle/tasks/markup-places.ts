// The places in a component's markup where the corpus asks an editor feature, such as hover.
import { parse } from 'svelte/compiler';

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
 * Where an editor asks: in each element's name and end tag, at each attribute and in
 * its quoted text value, and after the `&` of each character reference, as Svelte's parser places
 * them.
 */
export function asked(text: string): number[] {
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

/**
 * Where each word of the markup's texts ends, in document order. A word right after a tag or an
 * expression is left out: the official server reads its abbreviation back into that markup, and
 * replaces the tag with it.
 */
export function wordEnds(text: string): number[] {
	const shift = text.startsWith('\uFEFF') ? 1 : 0;
	const source = text.slice(shift);
	const ast = parse(source, { modern: true }) as unknown as Record<string, unknown>;
	const offsets: number[] = [];
	const visit = (value: unknown): void => {
		if (Array.isArray(value)) return value.forEach(visit);
		if (!value || typeof value !== 'object') return;
		const node = value as Node;
		if (node.type === 'Text') {
			for (const word of source.slice(node.start, node.end).matchAll(/[^ \t\n\r\f]+/g)) {
				const start = node.start + word.index;
				if (start === 0 || /[ \t\n\r\f]/.test(source[start - 1]!))
					offsets.push(start + word[0].length + shift);
			}
		}
		for (const [key, child] of Object.entries(node)) {
			if (key !== 'attributes' && MARKUP.has(key)) visit(child);
		}
	};
	visit(ast.fragment);
	return offsets.toSorted((a, b) => a - b);
}

/** The fields of the markup's nodes that hold more markup nodes. */
const MARKUP = new Set([
	'fragment',
	'nodes',
	'attributes',
	'consequent',
	'alternate',
	'body',
	'fallback',
	'pending',
	'then',
	'catch',
	'value',
]);

/** The fields of the markup's nodes that hold an expression. */
const EXPRESSIONS = new Set(['expression', 'test', 'tag', 'key']);

/**
 * Where each node of a component's markup starts and ends, its attributes and their values too,
 * and where each of their expressions starts, as Svelte's parser places them: where an editor
 * grows a selection from.
 */
export function edges(text: string): number[] {
	const shift = text.startsWith('\uFEFF') ? 1 : 0;
	const ast = parse(text.slice(shift), { modern: true }) as unknown as Record<string, unknown>;
	const offsets = new Set<number>();
	const visit = (value: unknown): void => {
		if (Array.isArray(value)) return value.forEach(visit);
		if (!value || typeof value !== 'object') return;
		const node = value as Node;
		if (typeof node.start === 'number' && typeof node.end === 'number') {
			offsets.add(node.start);
			offsets.add(node.end);
		}
		for (const [key, child] of Object.entries(node)) {
			if (MARKUP.has(key)) visit(child);
			const expression = child as Node | null;
			if (EXPRESSIONS.has(key) && typeof expression?.start === 'number') {
				offsets.add(expression.start);
			}
		}
	};
	visit(ast.fragment);
	return [...offsets].map((offset) => offset + shift).toSorted((a, b) => a - b);
}
