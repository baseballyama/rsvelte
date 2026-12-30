<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

<svelte:boundary>
	{@const value = await load(1)}
	<p>{value}</p>
	{#snippet pending()}
		<p>loading</p>
	{/snippet}
	{#snippet failed(error)}
		<p>{error.message}</p>
	{/snippet}
</svelte:boundary>
<svelte:boundary failed={second.failed} onerror={second.report}>
	{await load(2)}
</svelte:boundary>
