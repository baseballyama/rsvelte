<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

{#key await load(1)}
	<p>a</p>
{/key}
{#key second.id}
	<Child />
{/key}
{#await second.promise}
	waiting
{:then value}
	{value}
{:catch error}
	{error}
{/await}
{#await await load(2) then value}
	{value}
{/await}
{#await load(3) then { a = first }}
	{a}
{/await}
