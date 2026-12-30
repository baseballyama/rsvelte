<script lang="ts">
	let { page }: { page: number } = $props();
</script>

{#key page}
	{const page = 'inner'}
	<p>{page}</p>
{/key}
