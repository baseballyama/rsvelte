<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	let { extra } = $props();
</script>

{#each [1, 2] as item}
	{const value = await load(item)}
	{let count = $state(value.length)}
	{const double = $derived(count * 2)}
	<Child {value} {double} />
	<button onclick={() => count++}>{count}</button>
{/each}
