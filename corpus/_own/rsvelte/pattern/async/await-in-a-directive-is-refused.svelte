<script>
	import { load } from './data.js';
	import { fade } from 'svelte/transition';
</script>

<div transition:fade={await load()}></div>
