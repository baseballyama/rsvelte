<script>
	let list = $state([1]);

	function f(a) {
		if (a) {
			$inspect(...a);
		}
	}
	$inspect(...list);
	$inspect(1, ...list).with(f);
</script>

<button onclick={() => f(list)}>{list.length}</button>
