<script lang="ts" generics="T">
	let { rows, getRowKey }: { rows: T[]; getRowKey: (row: T, index: number) => string } = $props();
</script>

{#each rows as row, index (getRowKey(row, index))}
	<p>{index}</p>
{/each}
