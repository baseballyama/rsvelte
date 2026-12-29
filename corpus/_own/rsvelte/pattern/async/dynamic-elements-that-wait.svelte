<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

<svelte:element this={first.tag} class={await load(1)} title={plain}>
	{await load(2)}
</svelte:element>
<svelte:element this={plain} {...second}></svelte:element>
