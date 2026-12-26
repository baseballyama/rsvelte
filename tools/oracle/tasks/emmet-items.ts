// What the corpus records of the Emmet abbreviations the server offers at a place.
import { createHash } from 'node:crypto';
import type { CompletionItem, Position } from './language-server.ts';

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
 * Where `position` is, how many of `items` are Emmet's and the sha256 of those, apart by U+0002;
 * nothing without one.
 */
export function emmetLine(position: Position, items: readonly CompletionItem[]): string {
	const expanded = items.filter((item) => item.detail === 'Emmet Abbreviation');
	if (!expanded.length) return '';
	const all = expanded.map(fields).join('\u0002');
	const hash = createHash('sha256').update(all).digest('hex').slice(0, 16);
	return `${at(position)} ${expanded.length} ${hash}\n`;
}
