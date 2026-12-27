<script>
	let { C, v } = $props();
</script>

<C>
	{const x = $derived(v + 1)}
	{@const y = v + 2}
	<div>
		{#snippet s()}{x}{y}{/snippet}
		{@render s()}
	</div>
	{#if v}
		{#snippet t()}{x}{y}{/snippet}
		{@render t()}
	{/if}
</C>
