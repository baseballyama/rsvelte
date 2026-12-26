<script lang="ts">
	import type { Snippet } from 'svelte';

	let {
		left,
		right,
		view,
		dragging = $bindable(false),
		pulse,
	}: {
		left: Snippet;
		right: Snippet;
		/** The pane a narrow window shows. */
		view: 'left' | 'right';
		dragging?: boolean;
		/** Each new number sends a light down the seam: the code reached the preview. */
		pulse: number;
	} = $props();

	let share = $state(50);
	let container: HTMLElement | undefined = $state();

	const set = (percent: number) => (share = Math.min(80, Math.max(20, percent)));

	function move(event: PointerEvent) {
		if (!dragging || !container) return;
		const { left: start, width } = container.getBoundingClientRect();
		set(((event.clientX - start) / width) * 100);
	}

	function keydown(event: KeyboardEvent) {
		const step = { ArrowLeft: -5, ArrowRight: 5 }[event.key];
		if (step === undefined) return;
		event.preventDefault();
		set(share + step);
	}
</script>

<div class={['split', view]} bind:this={container} style:--share="{share}%">
	<div class="pane first">{@render left()}</div>
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class={['seam', { dragging }]}
		role="separator"
		aria-orientation="vertical"
		aria-label="Width of the editor"
		aria-valuemin="20"
		aria-valuemax="80"
		aria-valuenow={Math.round(share)}
		tabindex="0"
		onpointerdown={(event) => {
			event.currentTarget.setPointerCapture(event.pointerId);
			dragging = true;
		}}
		onpointermove={move}
		onpointerup={() => (dragging = false)}
		onpointercancel={() => (dragging = false)}
		ondblclick={() => (share = 50)}
		onkeydown={keydown}
	>
		{#key pulse}{#if pulse}<span></span>{/if}{/key}
	</div>
	<div class="pane second">{@render right()}</div>
</div>

<style>
	.split {
		display: grid;
		grid-template-rows: minmax(0, 1fr);
		grid-template-columns: minmax(0, var(--share)) 1px minmax(0, 1fr);
		height: 100%;
	}

	.pane {
		min-width: 0;
		min-height: 0;
	}

	.seam {
		position: relative;
		z-index: 1;
		background: var(--line);
		cursor: col-resize;
		touch-action: none;
		outline: none;

		/* A wider target than the line. */
		&::before {
			position: absolute;
			inset: 0 -5px;
			content: '';
		}

		&:hover,
		&:focus-visible,
		&.dragging {
			box-shadow: 0 0 0 1px var(--link);
			background: var(--link);
		}
	}

	span {
		position: absolute;
		inset: 0 -1px;
		background: linear-gradient(transparent, var(--link) 70%, transparent) no-repeat 0 0 / 100% 40%;
		pointer-events: none;
		animation: run 0.55s ease-in both;
	}

	@keyframes run {
		from {
			background-position: 0 -70%;
		}

		to {
			background-position: 0 170%;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		span {
			display: none;
		}
	}

	@media (max-width: 50rem) {
		.split {
			grid-template-columns: minmax(0, 1fr);
		}

		.seam,
		.left .second,
		.right .first {
			display: none;
		}
	}
</style>
