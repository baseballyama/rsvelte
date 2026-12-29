<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

{#if plain}
	{@const one = first.a + second.b}
	{@const { x, y } = await load(1)}
	{@const three = one + x}
	{@const free = 1}
	<p>{one} {x} {y} {three} {free}</p>
{/if}
{#snippet show(value)}
	{@const copy = first[value]}
	{copy}
{/snippet}
{@render show(plain)}
