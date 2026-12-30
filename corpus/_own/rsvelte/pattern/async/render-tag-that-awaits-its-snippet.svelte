<script>
	import { load } from './data.js';
</script>

<div>{@render (await load(1))(await load(2))}</div>
