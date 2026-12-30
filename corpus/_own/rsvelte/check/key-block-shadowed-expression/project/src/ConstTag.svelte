<script lang="ts">
	let { page }: { page: number } = $props();
</script>

{#key page}
	{@const page = 1}
	<p>{page}</p>
{/key}
