import type { Task } from '../types.ts';
import { type Position, withDocument } from './language-server.ts';
import { stylesheetPlaces } from './stylesheet-places.ts';

const at = (position: Position): string => `${position.line}:${position.character}`;

/**
 * The highlights the server's CSS part shows at the asked offsets in a style sheet, a line each:
 * where it was asked, then each highlight's range and kind.
 */
const task: Task = {
	id: 'svelte.css-highlight',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	run(unit, src) {
		const lines = withDocument(unit.path, src, (_html, opened, css) =>
			stylesheetPlaces(src, true).map((offset) => {
				const position = opened.positionAt(offset);
				const found = css.findDocumentHighlight(opened, position) ?? [];
				const ranges = found.map(
					({ range, kind }) => ` ${at(range.start)}-${at(range.end)} ${kind ?? ''}`,
				);
				return `${at(position)}${ranges.join('')}\n`;
			}),
		);
		return { highlight: { text: lines.join(''), ext: 'highlight.txt', compare: 'text' } };
	},
};
export default task;
