<script lang="ts">
	let { page }: { page: number } = $props();
</script>

{#key page}
	{let page = $state('')}
	<input bind:value={page} />
{/key}
