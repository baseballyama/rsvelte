<script>
	"use strict";
	let { x } = $props();
	let a = "a".length + /a/.test(x) + (1).toFixed();
	"not a directive";
	$effect(() => {});
</script>

<p>{x}{a}</p>
