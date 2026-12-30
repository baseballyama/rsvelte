<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	const first = await load(id);
	const second = await other(first);
	let plain = $state('p');
	const derived = $derived(second.name + plain);
</script>

<input value={await load(1)} checked={await load(2)} />
<input type="checkbox" bind:checked={second.ok} />
<input type="checkbox" bind:group={second.list} value={first} />
<input bind:value={second.name} title={first} />
<textarea value={await load(3)}></textarea>
<textarea bind:value={second.name}></textarea>
<div contenteditable="true" bind:innerHTML={second.html}></div>
<select value={await load(4)}>
	<option value={await load(5)}>{await load(6)}</option>
	<option>{await load(7)}</option>
	<option>{first}</option>
</select>
<select bind:value={second.name}>
	{#each second.list as item}
		<option value={item}>{item}</option>
	{/each}
</select>
