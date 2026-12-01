import { createHash } from 'node:crypto';
import type { Task } from '../types.ts';
import { type CompletionItem, type Position, withDocumentAsync } from './language-server.ts';
import { stylesheetPlaces } from './stylesheet-places.ts';

const at = (position: Position): string => `${position.line}:${position.character}`;

/** The fields of `item` that an editor reads, in a fixed order, apart by U+0001. */
function fields(item: CompletionItem): string {
	const edit = item.textEdit;
	const documentation = item.documentation;
	return [
		item.label,
		item.kind ?? '',
		item.sortText ?? '',
		item.filterText ?? '',
		item.insertText ?? '',
		item.insertTextFormat ?? '',
		edit ? `${at(edit.range.start)}-${at(edit.range.end)}` : '',
		edit?.newText ?? '',
		typeof documentation === 'string'
			? `text:${documentation}`
			: documentation
				? `${documentation.kind}:${documentation.value}`
				: '',
		item.command?.command ?? '',
		item.detail ?? '',
		(item.tags ?? []).join(','),
	].join('\u0001');
}

/**
 * The completions the server's CSS part offers at the asked offsets in a style sheet: where each
 * was asked, how many items it has, whether the list is incomplete, and the sha256 of the items,
 * apart by U+0002. An offset the server offers nothing at has no line.
 */
const task: Task = {
	id: 'svelte.css-completion',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	async run(unit, src) {
		const offsets = stylesheetPlaces(src, true);
		const lines = await withDocumentAsync(unit.path, src, (opened, css) =>
			Promise.all(
				offsets.map(async (offset) => {
					const position = opened.positionAt(offset);
					const list = await css.getCompletions(opened, position);
					if (!list) return '';
					const items = list.items.map(fields).join('\u0002');
					const hash = createHash('sha256').update(items).digest('hex').slice(0, 16);
					const incomplete = list.isIncomplete ? 1 : 0;
					return `${at(position)} ${list.items.length} ${incomplete} ${hash}\n`;
				}),
			),
		);
		return { completion: { text: lines.join(''), ext: 'completion.txt', compare: 'text' } };
	},
};
export default task;
