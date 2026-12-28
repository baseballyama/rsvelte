<script>
	import fallback, { read } from './read.js';
	import * as namespace from './read.js';

	let { load, make = () => ({ first: 1, rest: [2] }) } = $props();
	const local = () => 1;
	function declared() {
		return { first: 1 };
	}

	const imported = $derived(read());
	const defaulted = $derived(fallback());
	const member = $derived(namespace.read());
	const global = $derived(structuredClone());
	const constant = $derived(local());
	const property = $derived(load());
	const deep = $derived.deep(read());
	const by = $derived.by(read);
	const { first } = $derived(declared());
	const { rest: [second] } = $derived(make());
	const again = $derived(imported);

	function nested() {
		const inner = $derived(read());
		return () => inner;
	}
	const inner = nested();
</script>

<p>{imported}{defaulted}{member}{global}{constant}{property}{deep}{by}</p>
<p>{first}{second}{again}{inner()}</p>
