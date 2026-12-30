<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	let { extra } = $props();
</script>

<div
	title={await load(1)}
	class={[await load(2), 'b']}
	class:active={await load(3)}
	style:color={await load(4)}
	style:width|important="{await load(5)}px"
	data-id="a {await load(6)} {id}"
	{...await load(7)}
>
	{await load(8)}
</div>
<p id={await load(await other(id))} lang={id} hidden={await load(9)}>text</p>
<p class="a {await load(10)}" style="color: {await load(11)}">text</p>
<p class:on={await load(12)} style:color={await load(13)}>text</p>
