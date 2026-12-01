import { createHash } from 'node:crypto';
import type { Task } from '../types.ts';
import { type Position, withDocument } from './language-server.ts';
import { stylesheetPlaces } from './stylesheet-places.ts';

const at = (position: Position): string => `${position.line}:${position.character}`;

/**
 * Each hover the server's CSS part shows at the asked offsets, by where it was asked and the text
 * it covers, with the sha256 of its contents. A selector's hover is a list of marked strings,
 * hashed as an editor joins them into markdown.
 */
const task: Task = {
	id: 'svelte.css-hover',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	run(unit, src) {
		const offsets = stylesheetPlaces(src);
		const lines = withDocument(unit.path, src, (_html, opened, css) =>
			offsets.flatMap((offset) => {
				const position = opened.positionAt(offset);
				const hover = css.doHover(opened, position);
				if (!hover) return [];
				const { contents } = hover;
				const [kind, value] =
					typeof contents === 'string'
						? ['text', contents]
						: Array.isArray(contents)
							? [
									'marked',
									contents
										.map((item) =>
											typeof item === 'string'
												? item
												: `\`\`\`${item.language}\n${item.value}\n\`\`\``,
										)
										.join('\n\n'),
								]
							: [contents.kind, contents.value];
				const hash = createHash('sha256').update(value).digest('hex').slice(0, 16);
				const { start, end } = hover.range;
				return [`${at(position)} ${at(start)}-${at(end)} ${kind} ${hash}\n`];
			}),
		);
		return { hover: { text: lines.join(''), ext: 'hover.txt', compare: 'text' } };
	},
};
export default task;
