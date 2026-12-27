// Which type errors no one else shows yet.

/** One problem, as much of it as the choice reads. */
export interface Problem {
	source?: string;
	code?: string | number | { value: string | number };
	range: { start: { line: number; character: number } };
}

/**
 * The problems of `given` to show, without the type errors that others show. `all` is what the
 * editor shows now, `ours` the part of it that came from an earlier `given`.
 */
export function unseen<T extends Problem>(given: T[], all: Problem[], ours: Problem[]): T[] {
	const others = new Map<string, number>();
	for (const problem of all) others.set(key(problem), (others.get(key(problem)) ?? 0) + 1);
	for (const problem of ours) others.set(key(problem), (others.get(key(problem)) ?? 0) - 1);
	return given.filter((problem) => problem.source !== 'ts' || (others.get(key(problem)) ?? 0) <= 0);
}

function key({ source, code, range }: Problem): string {
	const value = typeof code === 'object' ? code.value : code;
	return `${source} ${value} ${range.start.line}:${range.start.character}`;
}
