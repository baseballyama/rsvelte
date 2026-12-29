<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

{#if first}
	a
{:else if first.b}
	b
{:else if second}
	c
{:else if await load(1)}
	d
{:else if plain}
	e
{:else}
	f
{/if}
{#if await load(2)}
	<p>g</p>
{:else if plain}
	h
{/if}
{#if plain}
	i
{:else if await load(3)}
	j
{/if}
