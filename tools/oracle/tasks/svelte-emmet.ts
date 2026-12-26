import { withFixedRandom } from '../emmet-helper.ts';
import type { Task } from '../types.ts';
import { emmetLine } from './emmet-items.ts';
import { withDocumentLater, withEmmet } from './language-server.ts';
import { wordEnds } from './markup-places.ts';

/**
 * The Emmet abbreviations the server expands at the end of each word of the markup's texts: how
 * many words there are, then for each one with an expansion where it ends, how many items it has
 * and the sha256 of the items, apart by U+0002.
 */
const task: Task = {
	id: 'svelte.emmet',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	async run(unit, src) {
		const offsets = wordEnds(src);
		let text = `${offsets.length} words\n`;
		await withEmmet(() =>
			withDocumentLater(unit.path, src, async (html, opened) => {
				for (const offset of offsets) {
					const position = opened.positionAt(offset);
					// oxlint-disable-next-line no-await-in-loop -- each place has the random numbers for itself
					const list = await withFixedRandom(() => html.getCompletions(opened, position));
					text += emmetLine(position, list?.items ?? []);
				}
			}),
		);
		return { emmet: { text, ext: 'emmet.txt', compare: 'text' } };
	},
};
export default task;
