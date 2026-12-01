import type { Task } from '../types.ts';
import { type Position, withDocument } from './language-server.ts';

const at = (position: Position): string => `${position.line}:${position.character}`;

/**
 * The ranges the server's HTML part edits together at each offset, a line for each run of offsets
 * that answers the same: the run's first and last place, then each range. An offset it answers
 * nothing at has no line.
 */
const task: Task = {
	id: 'svelte.linked-editing',
	oracles: ['svelte-language-server'],
	variants: [{ id: 'default', options: {} }],
	appliesTo: (unit) => unit.lang === 'svelte',
	run(unit, src) {
		const runs = withDocument(unit.path, src, (html, opened) => {
			const lines: string[] = [];
			let run: { first: number; last: number; ranges: string } | undefined;
			const flush = () => {
				if (!run) return;
				const first = at(opened.positionAt(run.first));
				const last = at(opened.positionAt(run.last));
				lines.push(`${first} ${last}${run.ranges}\n`);
				run = undefined;
			};
			for (let offset = 0; offset <= src.length; offset++) {
				const found = html.getLinkedEditingRanges(opened, opened.positionAt(offset));
				const ranges = (found?.ranges ?? [])
					.map((range) => ` ${at(range.start)}-${at(range.end)}`)
					.join('');
				if (run && ranges === run.ranges && offset === run.last + 1) {
					run.last = offset;
					continue;
				}
				flush();
				if (ranges) run = { first: offset, last: offset, ranges };
			}
			flush();
			return lines;
		});
		return { linked: { text: runs.join(''), ext: 'linked-editing.txt', compare: 'text' } };
	},
};
export default task;
