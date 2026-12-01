// The places in a component's style sheet where the corpus asks an editor feature, such as hover.
import { parse } from 'svelte/compiler';

interface Node {
	type: string;
	start: number;
	end: number;
	[key: string]: unknown;
}

interface Selector extends Node {
	children: { selectors: Node[] }[];
}

/** The most places asked in one unit, so a long sheet does not swell the corpus. */
const LIMIT = 80;

/**
 * Where an editor asks: at the start and the end of each selector of a rule and at each simple
 * selector in it, at the start and the end of each declaration's property, and in each at-rule's
 * name, as Svelte's parser places them, and with `values` at the start and the end of each value.
 * A keyframe's selectors are no selectors to the editor. Only the first {@link LIMIT} in the sheet.
 */
export function stylesheetPlaces(text: string, values = false): number[] {
	// The parser leaves out a leading U+FEFF, and its offsets with it.
	const shift = text.startsWith('﻿') ? 1 : 0;
	const source = text.slice(shift);
	const ast = parse(source, { modern: true }) as unknown as { css: Node | null };
	// From a property's end to its value's start.
	const gap = /\s*:\s*/y;
	const offsets = new Set<number>();
	const visit = (nodes: Node[], keyframes: boolean): void => {
		for (const node of nodes) {
			if (node.type === 'Rule') {
				const { prelude, block } = node as unknown as {
					prelude: { children: Selector[] };
					block: { children: Node[] };
				};
				for (const selector of keyframes ? [] : prelude.children) {
					offsets.add(selector.start);
					offsets.add(selector.end);
					for (const relative of selector.children) {
						for (const simple of relative.selectors) offsets.add(simple.start);
					}
				}
				visit(block.children, false);
			} else if (node.type === 'Atrule') {
				const { name, block } = node as unknown as {
					name: string;
					block: { children: Node[] } | null;
				};
				offsets.add(node.start + 1);
				const inner = name.replace(/^-(webkit|moz|o|ms)-/, '') === 'keyframes';
				visit(block?.children ?? [], inner);
			} else if (node.type === 'Declaration') {
				const { property, value } = node as unknown as { property: string; value: string };
				offsets.add(node.start);
				offsets.add(node.start + property.length);
				if (values) {
					gap.lastIndex = node.start + property.length;
					const start = gap.exec(source) ? gap.lastIndex : -1;
					if (start >= 0 && source.startsWith(value, start)) {
						offsets.add(start);
						offsets.add(start + value.length);
					}
				}
			}
		}
	};
	visit((ast.css?.children as Node[] | undefined) ?? [], false);
	return [...offsets]
		.toSorted((a, b) => a - b)
		.slice(0, LIMIT)
		.map((offset) => offset + shift);
}
