<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

<Child value={await load(1)} other={await load(await other(2))} label="a {first}" />
<Child bind:value={second.name} />
<Child bind:value={() => second.name, (v) => (second.name = v)} />
<Child bind:this={second.child} />
<Child {...await load(3)} {...second} />
<Child --color={await load(4)} --size={first} />
<second.Part {plain} />
<Child>
	{await load(5)}
	{#snippet header()}
		{first}
	{/snippet}
</Child>
<Child {@attach second.attach} />
