import { createHash } from 'node:crypto';
import type { Task } from '../types.ts';
import { type Position, withDocument } from './language-server.ts';
import { asked } from './markup-places.ts';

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
