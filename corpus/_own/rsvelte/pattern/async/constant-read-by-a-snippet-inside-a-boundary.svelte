<script>
	import { load } from './load.js';

	const count = await load();
</script>

<svelte:boundary>
	{@const double = count * 2}

	{#snippet row()}
		<p>{double}</p>
	{/snippet}

	{@render row()}

	{#snippet pending()}
		<p>{count}</p>
	{/snippet}
</svelte:boundary>
