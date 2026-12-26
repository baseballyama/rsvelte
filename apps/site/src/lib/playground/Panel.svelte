<script lang="ts">
	import type { Snippet } from 'svelte';

	let {
		label,
		count,
		important = false,
		empty,
		actions,
		children,
	}: {
		label: string;
		count: number;
		/** Whether the count needs attention. */
		important?: boolean;
		/** What the panel says when the count is 0. */
		empty: string;
		actions?: Snippet;
		children: Snippet;
	} = $props();

	let open = $state(true);

	/** Keeps the newest entry in view, unless the reader scrolled up. */
	function follow(body: HTMLElement) {
		void count;
		if (body.scrollHeight - body.scrollTop - body.clientHeight < 80)
			body.scrollTop = body.scrollHeight;
	}
</script>

<section aria-label={label}>
	<div class="heading">
		<button type="button" aria-expanded={open} onclick={() => (open = !open)}>
			<svg viewBox="0 0 12 12" aria-hidden="true"><path d="M4 2.5 8 6l-4 3.5" /></svg>
			{label}
			<span class={['count', { important: important && count > 0 }]}>{count}</span>
		</button>
		{@render actions?.()}
	</div>
	{#if open}
		<div class="body" {@attach follow}>
			{#if count}
				{@render children()}
			{:else}
				<p>{empty}</p>
			{/if}
		</div>
	{/if}
</section>

<style>
	section {
		flex: none;
		border-top: 1px solid var(--line);
		background: var(--bg);
	}

	.heading {
		display: flex;
		justify-content: space-between;
		padding: 0 0.35rem;
		background: var(--chrome);

		:global(button) {
			display: flex;
			gap: 0.4rem;
			align-items: center;
			padding: 0.35rem 0.5rem;
			border: 0;
			color: var(--muted);
			background: none;
			font: inherit;
			font-size: 0.8rem;
			cursor: pointer;
		}

		:global(button:hover) {
			color: var(--fg);
		}
	}

	svg {
		width: 0.75rem;
		height: 0.75rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.5;
		transition: rotate 0.15s;
	}

	[aria-expanded='true'] svg {
		rotate: 90deg;
	}

	.count {
		padding: 0 0.4rem;
		border-radius: 1rem;
		color: var(--fg);
		background: var(--line);
		font-size: 0.7rem;
		line-height: 1.5;

		&.important {
			color: #fff;
			background: var(--accent);
		}
	}

	.body {
		max-height: min(13rem, 30vh);
		overflow: auto;
	}

	p {
		margin: 0;
		padding: 0.45rem 1rem;
		color: var(--muted);
		font-size: 0.82rem;
	}
</style>
