<script lang="ts">
	let { page }: { page: number } = $props();
</script>

{#key page}
	{#snippet page()}
		<p>inner</p>
	{/snippet}
	{@render page()}
{/key}
