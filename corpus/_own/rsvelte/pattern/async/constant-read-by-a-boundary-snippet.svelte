<script>
	import { load } from './load.js';

	const count = await load();
</script>

<svelte:boundary>
	{@const double = count * 2}
	<p>{double}</p>

	{#snippet failed()}
		<p>{double}</p>
	{/snippet}
</svelte:boundary>
