<script lang="ts">
	import { writable } from 'svelte/store';
	let count = $state(0);
	let obj = $state({ a: 1 });
	let { p = $bindable(0) } = $props();
	const s = writable(0);
	function f() {
		count!++; --count!; count! += 1; count! = 3;
		(count as number) = 4; (count satisfies number)++; (<number>count) = 5;
		[count!] = [1]; ({ a: count! } = { a: 2 });
		obj!.a = 2; obj.a!++;
		p! = 1; p!++;
		$s! = 1; $s!++;
	}
</script>
<button onclick={() => { count!++; p! = 2; }}>{count}</button>
