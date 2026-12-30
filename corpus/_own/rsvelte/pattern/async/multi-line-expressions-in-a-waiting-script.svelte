<script>
	import { load, use } from './data.js';

	const data = await load(
		'/api',
		{ first: 1,
			second: 2 }
	);
	const total = data.items
		.filter((item) => item.ok)
		.map((item) => item.price)
		.reduce(
			(a, b) =>
				a + b,
			0
		);
	use(
		total,
		`a ${
			total
		} b`
	);
	const { name = await load('name'), ...others } = data,
		[head, , tail = total] = data.items;
	let label = $derived(
		total > 1
			? 'many'
			: 'one'
	);
	class Box {
		value = $state(total);
	}
	function box() {
		return new Box();
	}
</script>

<p>{name} {head} {tail} {label} {others.kind} {box().value}</p>
