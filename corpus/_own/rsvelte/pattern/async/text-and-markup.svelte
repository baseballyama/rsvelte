<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

<h1>{await load(1)}, {plain} and {first}</h1>
{first}
{@html await load(2)}
{@html second.html}
<div>{@html await load(3)}</div>
<div>{@html first}</div>
{derived}
