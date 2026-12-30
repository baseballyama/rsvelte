<script>
	import { load, other } from './data.js';
	import Child from './Child.svelte';

	let id = $state(1);
	let { extra } = $props();
</script>

<Child>
	<p slot="named" title={await load(1)}>{await load(2)}</p>
</Child>
