<script>
	import { load } from './data.js';
</script>

<svelte:element this={await load(1)}>text</svelte:element>
