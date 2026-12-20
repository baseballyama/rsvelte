import type { Task } from '../types.ts';
import { type Position, withDocumentLater } from './language-server.ts';
import { edges } from './markup-places.ts';

const at = (position: Position): string => `${position.line}:${position.character}`;

/**
 * The selection ranges the server's Svelte part gives where each node of the markup starts and
 * ends, a line each: where it was asked, then each range from the innermost out. A place it gives
 * none at has no line, and a component the compiler rejects has its error instead.
 */
const task: Task = {
	id: 'svelte.selection',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	async run(unit, src) {
		const offsets = edges(src);
		const answered = await withDocumentLater(unit.path, src, async (_html, opened, svelte) => {
			// The server answers nothing in a component the compiler rejects, so say why.
			await (await svelte.getSvelteDoc(opened)).getCompiled();
			const lines: string[] = [];
			// One place at a time: the server walks the whole tree for each, which in parallel
			// takes more memory than a worker has on a large component.
			for (const offset of offsets) {
				const position = opened.positionAt(offset);
				let ranges = '';
				// oxlint-disable-next-line no-await-in-loop -- one place at a time, as said above
				const found = await svelte.getSelectionRange(opened, position);
				for (let range = found ?? undefined; range;) {
					ranges += ` ${at(range.range.start)}-${at(range.range.end)}`;
					range = range.parent;
				}
				if (ranges) lines.push(`${at(position)}${ranges}\n`);
			}
			return lines;
		});
		return { selection: { text: answered.join(''), ext: 'selection.txt', compare: 'text' } };
	},
};
export default task;
