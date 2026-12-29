<script>
	import Child from './Child.svelte';
	let items = $state([1]);
	let value = $state(1);
</script>

<svelte:head><title>{$inspect(value)}title {value}</title></svelte:head>
{$inspect(value)}
<p>a{$inspect(value)}b</p>
<p>{$inspect(value).with(console.trace)}</p>
{#each items as item, index (item)}{$inspect(item, index)}<b>{item}</b>{/each}
{#each items as item}{item}{:else}{$inspect(value)}{/each}
{#if value}{$inspect(value)}<Child />{/if}
<Child>{$inspect(value)}</Child>
<select><option>{$inspect(value)}{value}</option></select>
<svelte:element this={value}>{$inspect(...items)}</svelte:element>
<div contenteditable="true" bind:innerHTML={value}>{$inspect(value)}</div>
