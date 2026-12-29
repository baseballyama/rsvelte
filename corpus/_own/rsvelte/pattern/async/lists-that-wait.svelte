<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

<ul>
	{#each await load(1) as item, index (item.id)}
		<li>{index}: {item.name}</li>
	{:else}
		<li>none</li>
	{/each}
</ul>
{#each second.list as { a, b = first }}
	{a}{b}
{/each}
{#each second.list as item}
	<input bind:value={item.name} />
{/each}
