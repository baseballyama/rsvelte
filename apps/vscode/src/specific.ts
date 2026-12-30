// Which of two settings of one name counts, as VS Code's own TypeScript decides it.

/** Where a setting has a value, as VS Code's `inspect` tells it. */
interface Places {
	globalValue?: unknown;
	workspaceValue?: unknown;
	workspaceFolderValue?: unknown;
}

/** Both settings of one name: the one for all scripts, and the older one for TypeScript. */
export interface Pair {
	unified: Places | undefined;
	typescript: Places | undefined;
}

/**
 * `settings`, the values of the `js/ts` section, without those that the `typescript` section sets in
 * a more specific place. The type checker prefers any `js/ts` value it gets, a default too.
 */
export function withoutOutranked(settings: unknown, find: (name: string) => Pair): unknown {
	const visit = (value: unknown, name: string): unknown => {
		if (typeof value !== 'object' || value === null || Array.isArray(value)) {
			const { unified, typescript } = find(name);
			return rank(typescript) > rank(unified) ? undefined : value;
		}
		const kept = Object.entries(value)
			.map(([key, inner]) => [key, visit(inner, name === '' ? key : `${name}.${key}`)] as const)
			.filter(([, inner]) => inner !== undefined);
		return Object.fromEntries(kept);
	};
	return typeof settings === 'object' && settings !== null ? visit(settings, '') : settings;
}

/** How specific the place of a value is: 0 where only its default is. */
function rank(places: Places | undefined): number {
	if (places?.workspaceFolderValue !== undefined) return 3;
	if (places?.workspaceValue !== undefined) return 2;
	return places?.globalValue === undefined ? 0 : 1;
}
