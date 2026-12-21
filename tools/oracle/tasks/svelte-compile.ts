import { compile } from 'svelte/compiler';
import { compileArtifacts } from './compile-artifacts.ts';
import type { Task } from '../types.ts';

// `filename` is the unit's path: it feeds the component name and the CSS scoping hash, so every
// implementation compared against these snapshots must pass the same value.
const task: Task = {
	id: 'svelte.compile',
	oracles: ['svelte'],
	variants: [
		{ id: 'client', options: { generate: 'client' } },
		{ id: 'server', options: { generate: 'server' } },
		{ id: 'client-dev', options: { generate: 'client', dev: true } },
		{ id: 'server-dev', options: { generate: 'server', dev: true } },
		{ id: 'client-hmr', options: { generate: 'client', dev: true, hmr: true } },
	],
	appliesTo: (unit) => unit.lang === 'svelte',
	run: (unit, src, variant) =>
		compileArtifacts(() => compile(src, { filename: unit.path, runes: true, ...variant.options })),
};
export default task;
