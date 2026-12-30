<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	let { extra } = $props();
</script>

<div title={await load(1)}>
	{const value = await load(2)}
	{const { a, b = value } = await load(3)}
	{const later = value.name}
	<p>{value} {a} {b} {later}</p>
</div>
<section>
	{let plain = 1}
	{plain}
</section>
