import { createHash } from 'node:crypto';
import { withFixedRandom } from '../emmet-helper.ts';
import type { Task } from '../types.ts';
import {
	type CompletionItem,
	type Position,
	withDocumentLater,
	withEmmet,
} from './language-server.ts';
import { wordEnds } from './markup-places.ts';

const at = (position: Position): string => `${position.line}:${position.character}`;

/** The fields of `item` that an editor reads, in a fixed order, apart by U+0001. */
function fields(item: CompletionItem): string {
	const { range, newText } = item.textEdit!;
	return [
		item.label,
		`${at(range.start)}-${at(range.end)}`,
		item.sortText ?? '',
		item.filterText ?? '',
		newText,
		item.documentation as string,
	].join('\u0001');
}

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
					const items = (list?.items ?? []).filter((item) => item.detail === 'Emmet Abbreviation');
					if (!items.length) continue;
					const all = items.map(fields).join('\u0002');
					const hash = createHash('sha256').update(all).digest('hex').slice(0, 16);
					text += `${at(position)} ${items.length} ${hash}\n`;
				}
			}),
		);
		return { emmet: { text, ext: 'emmet.txt', compare: 'text' } };
	},
};
export default task;
