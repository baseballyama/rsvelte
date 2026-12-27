// Reads the syntax tree that the compiler's `parse` returns.

export type SourceRange = { start: number; end: number };

/** What a row says by itself, and the line numbers that repeat the offsets. */
const HIDDEN = new Set(['type', 'start', 'end', 'loc', 'name_loc']);

/** Whether a value has fields to open. */
export function isBranch(value: unknown): value is object {
	return typeof value === 'object' && value !== null && !(value instanceof RegExp);
}

export function fieldsOf(branch: object): [string, unknown][] {
	return Object.entries(branch).filter(([name]) => !HIDDEN.has(name));
}

export function rangeOf(branch: object): SourceRange | undefined {
	const { start, end } = branch as Partial<SourceRange>;
	return typeof start === 'number' && typeof end === 'number' ? { start, end } : undefined;
}

/** The node's type, and the name or the text that tells it from its neighbors. */
export function titleOf(branch: object): { type?: string; detail?: string } {
	const { type, name, raw, data } = branch as Record<string, unknown>;
	if (typeof type !== 'string') return {};
	const detail = [name, raw, data].find((value) => typeof value === 'string');
	return { type, detail: typeof detail === 'string' ? detail.trim() : undefined };
}

/** The branches from `root` to the smallest node around a selection, or none. */
export function pathTo(root: object, selection: SourceRange): object[] {
	const range = rangeOf(root);
	if (range && !contains(range, selection)) return [];
	for (const [, value] of fieldsOf(root)) {
		if (!isBranch(value)) continue;
		const path = pathTo(value, selection);
		if (path.length > 0) return [root, ...path];
	}
	return range ? [root] : [];
}

function contains({ start, end }: SourceRange, selection: SourceRange): boolean {
	// A cursor between two nodes belongs to the second.
	const inside = selection.start < end || selection.start < selection.end;
	return inside && start <= selection.start && selection.end <= end;
}
