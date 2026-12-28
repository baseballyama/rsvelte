<script lang="ts">
	abstract class Shape {
		abstract area(): number;
		protected abstract name: string;
		abstract accessor label: string;
		abstract get sides(): number;
		accessor scale = 1;
		static accessor count: number;
	}
	class Square extends Shape {
		name = 'square';
		label = 'Square';
		area() {
			return 1;
		}
		get sides() {
			return 4;
		}
	}
</script>

<p>{new Square().area()}</p>
