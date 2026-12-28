<script lang="ts">
	let n = $state(0);
	if (n) declare function f(): void;
	else declare function g(): void;
	while (n < 0) declare function* k(): Generator;
</script>

<p>{n}</p>
