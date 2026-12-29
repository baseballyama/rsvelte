<script>
	let { items, promise } = $props();
</script>

{#each items as { a = /[}]/, b = /'/ }}{a}{b}{/each}
{#each items as [a = /[\]]/g, b = "]"], i (i)}{a}{b}{i}{/each}
{#await promise then { a = /}/ }}{a}{:catch { b = /\/\// }}{b}{/await}
{#if promise}
	{@const { a = /}/ } = promise}
	{a}
{/if}
