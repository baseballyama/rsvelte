<script>
	import { load } from './data.js';

	let id = $state(1);
	// svelte-ignore await_waterfall
	const a = $derived(await load(id));
	// svelte-ignore await_waterfall
	const b = $derived(await load(id));
	async function stream() {
		for await (const part of load(id)) {
			id += part;
		}
		// svelte-ignore await_reactivity_loss
		for await (const part of load(id)) id += part;
	}
</script>

<button onclick={stream}>{a} {b}</button>
