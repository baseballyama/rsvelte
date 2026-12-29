<script>
	let { user } = $props();
</script>

{#if user}
	{@const name = await user}
	{@const label = `${name}!`}
	<div>
		{name}
		{#snippet row()}<b>{label}</b>{/snippet}
		{@render row()}
	</div>
	<p>{label}{#snippet other()}x{/snippet}{@render other()}</p>
{/if}
