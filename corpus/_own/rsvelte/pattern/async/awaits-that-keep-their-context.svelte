<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const total = $derived((await load(1)) + (await load(id)) + id);
	const text = $derived(`${await load(2)} ${(await load(3)) ? await load(4) : id}`);
	const nested = $derived(await other(await load(5), id));
	const member = $derived((await load(6)).name);
	const pair = $derived([await load(7), await load(8)]);
	const object = $derived({ [await load(9)]: 1, get [await load(10)]() { return 1; }, ...(await load(11)) });
	let { extra } = $props();
</script>

<p>{total} {text} {nested} {member} {pair} {object}</p>
<p>{(await load(12)) + (await load(13))}{(await load(14)).name}{extra ?? (await load(15))}</p>
