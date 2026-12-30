import svelteCompile from './svelte-compile.ts';
import svelteCompileModule from './svelte-compile-module.ts';
import type { Task } from '../types.ts';

/**
 * `task` with `experimental.async`, on the units that name `await`. The option changes the others
 * only by one import, and by rejecting a boundary's snippet that reads a `{@const}` beside it.
 */
const withAsync = (task: Task): Task => ({
	...task,
	id: `${task.id}.async`,
	variants: task.variants
		.filter((v) => !v.options.hmr)
		.map(({ id, options }) => ({
			id,
			options: Object.assign({}, options, { experimental: { async: true } }),
		})),
	appliesTo: (unit) => task.appliesTo(unit) && /\bawait\b/.test(unit.src),
});

export const svelteCompileAsync = withAsync(svelteCompile);
export const svelteCompileModuleAsync = withAsync(svelteCompileModule);
