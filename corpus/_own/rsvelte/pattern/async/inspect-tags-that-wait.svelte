<script>
	import { load } from './load.js';

	const user = await load();
</script>

{$inspect(user)}
<p>{user}{$inspect(user)}</p>
