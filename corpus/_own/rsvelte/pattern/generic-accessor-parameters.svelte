<script lang="ts">
	class B {}
	class C extends B {
		readonly set m<T>(v: T) {}
		get n<T>(): number {
			return 1;
		}
	}
	const o = {
		set m<T>(v: T) {},
	};
</script>
