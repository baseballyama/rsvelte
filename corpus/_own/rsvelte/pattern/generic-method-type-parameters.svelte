<script lang="ts">
	abstract class Shape {
		// The area, scaled.
		area</* unit */ T extends (number | bigint) = number>(scale: T) /* x */ {
			class Inner {
				twice<U extends (number)>(value: U) {
					return value;
				}
			}
			return new Inner().twice(1);
		}
		static make<T> (value: T) {
			return value;
		}
		async *items<T>() {}
		get size<T>() {
			return 1;
		}
		render<T>(value: T): string;
		render(value: unknown) {
			return String(value);
		}
	}
	const helpers = { /* first */ wrap<T extends (boolean)>(value: T) { return value; }, plain: function <T>(value: T) { return value; } };
</script>

<p>{helpers.wrap(true)}</p>
