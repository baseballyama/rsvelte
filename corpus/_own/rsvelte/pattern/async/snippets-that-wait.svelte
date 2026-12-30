<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

{#snippet row(item, { size = second.size } = {})}
	<b>{item}{size}</b>
{/snippet}

{#snippet body()}
	{await load(1)}
{/snippet}

{@render row(await load(2), await load(3))}
{@render row(first)}
{@render body()}
{@render second.snippet?.(plain)}
<div>{@render first.snippet(await load(5))}</div>
