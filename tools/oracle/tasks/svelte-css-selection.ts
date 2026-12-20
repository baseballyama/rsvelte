import type { Task } from '../types.ts';
import { type Position, withDocument } from './language-server.ts';
import { stylesheetPlaces } from './stylesheet-places.ts';

const at = (position: Position): string => `${position.line}:${position.character}`;

/**
 * The selection ranges the server's CSS part gives at the asked offsets in a style sheet, a line
 * each: where it was asked, then each range from the innermost out.
 */
const task: Task = {
	id: 'svelte.css-selection',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	run(unit, src) {
		const lines = withDocument(unit.path, src, (_html, opened, css) =>
			stylesheetPlaces(src, true).map((offset) => {
				const position = opened.positionAt(offset);
				let ranges = '';
				for (let range = css.getSelectionRange(opened, position) ?? undefined; range;) {
					ranges += ` ${at(range.range.start)}-${at(range.range.end)}`;
					range = range.parent;
				}
				return `${at(position)}${ranges}\n`;
			}),
		);
		return { selection: { text: lines.join(''), ext: 'selection.txt', compare: 'text' } };
	},
};
export default task;
