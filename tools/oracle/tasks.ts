// A task is one measured behaviour: an oracle run over a unit, producing named artifacts, each with a
// comparator. The corpus holds only the svelte family: svue and vuelte run only over crate fixtures
// (behaviour/behaviour.test.ts), and vue.* over nothing yet.
import { svueCompile, vuelteCompile } from './tasks/behaviour.ts';
import svelteCheck from './tasks/svelte-check.ts';
import svelteCompile from './tasks/svelte-compile.ts';
import { svelteCompileAsync, svelteCompileModuleAsync } from './tasks/svelte-compile-async.ts';
import svelteCompileModule from './tasks/svelte-compile-module.ts';
import svelteCompileSourcemap from './tasks/svelte-compile-sourcemap.ts';
import svelteCompletion from './tasks/svelte-completion.ts';
import svelteCssColors from './tasks/svelte-css-colors.ts';
import svelteCssEmmet from './tasks/svelte-css-emmet.ts';
import svelteCssFolding from './tasks/svelte-css-folding.ts';
import svelteCssCompletion from './tasks/svelte-css-completion.ts';
import svelteCssHighlight from './tasks/svelte-css-highlight.ts';
import svelteCssHover from './tasks/svelte-css-hover.ts';
import svelteCssSelection from './tasks/svelte-css-selection.ts';
import svelteCssSymbols from './tasks/svelte-css-symbols.ts';
import svelteEmmet from './tasks/svelte-emmet.ts';
import svelteFolding from './tasks/svelte-folding.ts';
import svelteHover from './tasks/svelte-hover.ts';
import svelteLinkedEditing from './tasks/svelte-linked-editing.ts';
import svelteSymbols from './tasks/svelte-symbols.ts';
import svelteTagClose from './tasks/svelte-tag-close.ts';
import svelteFormat from './tasks/svelte-format.ts';
import svelteLint from './tasks/svelte-lint.ts';
import svelteParse from './tasks/svelte-parse.ts';
import svelteSelection from './tasks/svelte-selection.ts';
import tsCompile from './tasks/ts-compile.ts';
import vueCheck from './tasks/vue-check.ts';
import vueCompile from './tasks/vue-compile.ts';
import vueFormat from './tasks/vue-format.ts';
import vueLint from './tasks/vue-lint.ts';
import type { Task } from './types.ts';

// rsvelte's ts.check/default has no task: over Svelte documents it is the check svelte.check runs,
// so svelte.check's expected output is its oracle.
export const TASKS: Task[] = [
	svelteCheck,
	svelteCompile,
	svelteCompileAsync,
	svelteCompileModule,
	svelteCompileModuleAsync,
	svelteCompileSourcemap,
	svelteCompletion,
	svelteCssColors,
	svelteCssEmmet,
	svelteCssFolding,
	svelteCssCompletion,
	svelteCssHighlight,
	svelteCssHover,
	svelteCssSelection,
	svelteCssSymbols,
	svelteEmmet,
	svelteFolding,
	svelteHover,
	svelteLinkedEditing,
	svelteSymbols,
	svelteTagClose,
	svelteFormat,
	svelteLint,
	svelteParse,
	svelteSelection,
	svueCompile,
	tsCompile,
	vueCheck,
	vueCompile,
	vueFormat,
	vueLint,
	vuelteCompile,
];

export function taskById(id: string): Task {
	const task = TASKS.find((t) => t.id === id);
	if (!task) throw new Error(`unknown task ${id}; known: ${TASKS.map((t) => t.id).join(', ')}`);
	return task;
}
