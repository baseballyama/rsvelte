<script lang="ts">
	let { page }: { page: number } = $props();
</script>

{#key page.missing}
	{const page: number = 'inner'}
	<p>{page}</p>
{/key}
