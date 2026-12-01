import type { Task } from '../types.ts';
import { type Position, withDocument } from './language-server.ts';

const at = (position: Position): string => `${position.line}:${position.character}`;

/**
 * The colors the server's CSS part finds in a style sheet, a line each: the color's range, its
 * red, green, blue and alpha, then each way the server offers to write it, apart by tabs.
 */
const task: Task = {
	id: 'svelte.css-colors',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	run(unit, src) {
		const lines = withDocument(unit.path, src, (_html, opened, css) =>
			css.getDocumentColors(opened).map(({ color, range }) => {
				const ways = css.getColorPresentations(opened, range, color).map((way) => {
					const edit = way.textEdit?.range;
					const moved =
						edit && (at(edit.start) !== at(range.start) || at(edit.end) !== at(range.end));
					return moved ? `${way.label}@${at(edit.start)}-${at(edit.end)}` : way.label;
				});
				const { red, green, blue, alpha } = color;
				const head = `${at(range.start)}-${at(range.end)} ${red} ${green} ${blue} ${alpha}`;
				return [head, ...ways].join('\t') + '\n';
			}),
		);
		return { colors: { text: lines.join(''), ext: 'colors.txt', compare: 'text' } };
	},
};
export default task;
