<script lang="ts">
	class Box {
		declare map<T>(f: (x: number) => T): T {
			return f(1);
		}
	}
	const value = new Box().map((x) => x + 1);
</script>

<p>{value}</p>
