<script>
	import { load } from './data.js';
	let value = $state({});
</script>

<input bind:value={async () => await load(), (v) => (value = v)} />
