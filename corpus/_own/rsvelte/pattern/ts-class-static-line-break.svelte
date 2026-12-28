<script lang="ts">
	class Base {
		m() {}
	}

	class Field extends Base {
		static
		x = 1;
	}

	class Method extends Base {
		public static
		m() {}
	}

	class Generator extends Base {
		static
		async *g() {}
	}

	class Getter extends Base {
		static
		get r() {
			return 1;
		}
	}

	class Block extends Base {
		static
		{
			console.log('block');
		}
		static = 2;
	}

	const field = new Field();
	console.log(new Method(), new Generator(), new Getter(), new Block());
</script>

<p>{field.x}</p>
