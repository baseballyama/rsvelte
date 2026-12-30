// The SvelteKit project that features.ts uses each feature of the extension on.

export const PROJECT: Record<string, string> = {
	'package.json': JSON.stringify({
		private: true,
		type: 'module',
		devDependencies: { '@sveltejs/kit': '^2.0.0' },
	}),
	'.oxlintrc.json': JSON.stringify({ rules: { 'svelte/button-has-type': 'error' } }),
	'tsconfig.json': JSON.stringify({
		compilerOptions: {
			strict: true,
			skipLibCheck: true,
			module: 'esnext',
			moduleResolution: 'bundler',
			target: 'esnext',
			paths: { '$lib/*': ['./src/lib/*'] },
		},
		include: ['src'],
	}),
	'src/lib/math.ts': `/** Twice the number. */
export function double(value: number): number {
	return value * 2;
}
`,
	'src/lib/Button.svelte': `<script lang="ts">
	import { double } from './math';

	let { label, size = 1 }: { label: string; size?: number } = $props();
	let count = $state(0);

	function grow(by: number, twice: boolean): number {
		return twice ? double(by) : by;
	}
</script>

<button type="button" onclick={() => (count += grow(size, true))}>
	{label}
	{count}
</button>

<style>
	button {
		color: red;
	}
</style>
`,
	'src/App.svelte': `<script lang="ts">
	import Button from './lib/Button.svelte';
	import { double } from '$lib/math';

	const items = ['a', 'b'];
	const total = double(items.length);
</script>

<h1 class="title">{total} &amp; more</h1>
{#each items as item}
	<Button label={item} />
{/each}
<Button label="last"></Button>

<style>
	.title {
		color: #ff0000;
	}
</style>
`,
	'src/main.ts': `import App from './App.svelte';
import Button from './lib/Button.svelte';
import { double } from './lib/math';

export const all = [App, Button, double(1)];
`,
	'src/Plain.svelte': '<p>plain</p>\n',
	'src/Broken.svelte': '<p>{#if}</p>\n',
	'src/Image.svelte': '<img src="x.png" />\n',
	'src/Unsaved.svelte': '<p>before</p>\n',
	'src/Save.svelte': '<script>\nlet   a=1\n</script>\n<p   class="x">{a}</p>\n',
	'src/Missing.svelte': `<script lang="ts">
	const four = double(2);
</script>

<p>{four}</p>
`,
	'src/Moved.svelte': '<p>moved</p>\n',
	'src/Mover.svelte': `<script lang="ts">
	import Moved from './Moved.svelte';
</script>

<Moved />
`,
	'src/routes/+page.svelte': '<h1>home</h1>\n',
	'README.md': '# A project\n',
};
