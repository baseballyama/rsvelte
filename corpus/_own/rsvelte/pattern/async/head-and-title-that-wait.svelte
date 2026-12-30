<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

<svelte:head>
	<title>{await load(1)} {plain}</title>
	<meta name="description" content={await load(2)} />
</svelte:head>
<p>{first}</p>
