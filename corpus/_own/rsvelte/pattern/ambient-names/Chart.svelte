<script lang="ts">
	// A chart library loaded from a script tag, typed here.
	declare class Chart {
		constructor(canvas: HTMLCanvasElement, config: object);
		destroy(): void;
	}

	let canvas: HTMLCanvasElement;

	$effect(() => {
		const chart = new (window as any).Chart(canvas, { type: 'bar' });
		return () => chart.destroy();
	});
</script>

<canvas bind:this={canvas}></canvas>
