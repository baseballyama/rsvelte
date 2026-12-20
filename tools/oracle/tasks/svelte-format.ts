import * as prettier from 'prettier';
import * as sveltePlugin from 'prettier-plugin-svelte';
import type { Task } from '../types.ts';

// Written out so the snapshot does not depend on a prettier default changing.
export const FORMAT_OPTIONS = {
	parser: 'svelte',
	printWidth: 80,
	tabWidth: 2,
	useTabs: false,
	semi: true,
	singleQuote: false,
	trailingComma: 'all',
	bracketSpacing: true,
	svelteSortOrder: 'options-scripts-markup-styles',
	svelteIndentScriptAndStyle: true,
} as const;

const task: Task = {
	id: 'svelte.format',
	oracles: ['prettier', 'prettier-plugin-svelte'],
	variants: [
		{ id: 'default', options: {} },
		// A project's own settings: `sv create`'s `.prettierrc`, with the script and the style not
		// indented, as projects that report format divergences set them.
		{
			id: 'project',
			options: {
				useTabs: true,
				singleQuote: true,
				trailingComma: 'none',
				printWidth: 100,
				svelteIndentScriptAndStyle: false,
			},
		},
	],
	appliesTo: (unit) => unit.lang === 'svelte',
	async run(unit, src, variant) {
		const text = await prettier.format(src, {
			...FORMAT_OPTIONS,
			...variant.options,
			filepath: unit.path,
			plugins: [sveltePlugin as prettier.Plugin],
		});
		return { svelte: { text, ext: 'svelte', compare: 'text' } };
	},
};
export default task;
