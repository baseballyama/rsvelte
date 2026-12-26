import type { Task } from '../types.ts';
import { emmetLine } from './emmet-items.ts';
import { withDocumentAsync, withEmmet } from './language-server.ts';
import { stylesheetPlaces } from './stylesheet-places.ts';

/**
 * The Emmet abbreviations the server expands at the asked offsets in a style sheet, a line for each
 * that has any. A value is not asked at, as the server also offers whole properties there.
 */
const task: Task = {
	id: 'svelte.css-emmet',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	async run(unit, src) {
		const offsets = stylesheetPlaces(src);
		const lines = await withEmmet(() =>
			withDocumentAsync(unit.path, src, (opened, css) =>
				Promise.all(
					offsets.map(async (offset) => {
						const position = opened.positionAt(offset);
						const list = await css.getCompletions(opened, position);
						return emmetLine(position, list?.items ?? []);
					}),
				),
			),
		);
		return { emmet: { text: lines.join(''), ext: 'emmet.txt', compare: 'text' } };
	},
};
export default task;
