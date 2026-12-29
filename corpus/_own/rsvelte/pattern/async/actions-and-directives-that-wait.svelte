<script>
	import { load, other } from './data.js';
	import { fade } from 'svelte/transition';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

<div use:second.action={first} {@attach second.attach} bind:clientWidth={second.width}></div>
<div transition:fade={first.options} onclick={second.click}></div>
<div in:fade={{ delay: first }} out:fade bind:this={second.element}></div>
{#each second.list as item (item)}
	<div animate:second.flip={first}></div>
{/each}
<svelte:window onkeydown={second.click} bind:scrollY={second.y} />
