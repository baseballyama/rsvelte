<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	let { extra } = $props();
</script>

{#if id}
	{@const value = await load(id)}
	{@const next = other(value)}
	<Child {value} />
	<Child name={next.name} />
	<p>{value} and {next}</p>
{/if}
