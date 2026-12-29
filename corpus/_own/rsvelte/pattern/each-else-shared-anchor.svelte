<script>
	import Child from './Child.svelte';
	let { items, other, html } = $props();
</script>

{#each items as item}{item}{:else}<Child />{/each}
{#each items as item}{item}{:else}{#if other}a{/if}{/each}
{#each items as item}{item}{:else}{#each other as o}{o}{:else}<Child />{/each}{/each}
{#each items as item}{item}{:else}{@html html}{/each}
{#each items as item}{item}{:else}<!-- nothing -->{/each}
{#each items as item}{item}{:else}{@const a = 1}{/each}
<ul>{#each items as item}<li>{item}</li>{:else}<Child />{/each}</ul>
