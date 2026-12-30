<script>
	import { load, use, writable } from './load.js';

	const store = writable(0);
	let { items } = $props();
	let target = {};
	let latest = $state(0);
	let first, second;

	for await (var last of items) {
		use(last);
	}
	for await (target.value of items) use(target);
	for await (latest of items);
	for await ({ first, rest: latest } of items) {
		use(first);
	}
	for await ([second = await load()] of items) use(second);
	for await ($store of items) use($store);
	for await (const { name } of items) use(name);
	for await (const plain of items);
</script>

{last}{target.value}{latest}{first}{second}{$store}
