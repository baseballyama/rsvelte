<script lang="ts">
	class any {}
	const C = class never {};
	interface unknown {}
	type object = 1;
	function f<symbol>() {}
	console.log(new any(), C, f);
</script>
