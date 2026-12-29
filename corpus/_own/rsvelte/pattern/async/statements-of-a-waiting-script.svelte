<script module>
	export const shared = await import('./data.js');
</script>

<script>
	import { load, use } from './data.js';

	let before = $state(0);
	let { value, bound = $bindable(1), ...rest } = $props();
	const id = $props.id();
	await load('a');
	use(before);
	if (value) use(rest);
	for (const item of await load('list')) {
		use(item);
	}
	for await (const item of load('stream')) use(item);
	let count = $state(await load('count'));
	let list = $state([]);
	let raw = $state.raw(await load('raw'));
	const sum = $derived(count + (await load(before)));
	const by = $derived.by(() => count * 2);
	const { a, b: [c] } = $derived(await load('pair'));
	$effect(() => {
		use(count);
	});
	$effect.pre(() => use(raw));
	$inspect(count);
	count = await load('again');
	list.push(count);
	export function reset() {
		count = 0;
	}
	export const later = sum;
</script>

<button onclick={() => count++} {id}>{count} {sum} {by} {a} {c} {list.length} {raw} {bound}</button>
