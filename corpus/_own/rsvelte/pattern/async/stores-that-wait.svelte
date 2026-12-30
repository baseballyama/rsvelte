<script>
	import { load } from './data.js';
	import { other } from './store.js';

	const store = await load('store');
	const doubled = $derived($store * 2);
	function set() {
		$store = 3;
	}
</script>

<button onclick={set}>{$store} {doubled} {$other}</button>
