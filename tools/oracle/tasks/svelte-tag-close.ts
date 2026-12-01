import type { Task } from '../types.ts';
import { type Position, withDocument } from './language-server.ts';

const at = (position: Position): string => `${position.line}:${position.character}`;

/**
 * The end tag the server's HTML part writes after each `>` and `/`, a line each: where it was
 * asked, then the snippet. A place it writes nothing at has no line.
 */
const task: Task = {
	id: 'svelte.tag-close',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	run(unit, src) {
		const snippets = withDocument(unit.path, src, (html, opened) => {
			const found: string[] = [];
			for (let offset = 1; offset <= src.length; offset++) {
				const typed = src[offset - 1];
				if (typed !== '>' && typed !== '/') continue;
				const position = opened.positionAt(offset);
				const snippet = html.doTagComplete(opened, position);
				if (snippet !== null) found.push(`${at(position)} ${snippet}\n`);
			}
			return found;
		});
		return { tags: { text: snippets.join(''), ext: 'tag-close.txt', compare: 'text' } };
	},
};
export default task;
