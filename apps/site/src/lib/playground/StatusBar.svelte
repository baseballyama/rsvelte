<script lang="ts">
	import Spinner from './Spinner.svelte';

	/** What a tool last did: milliseconds, or that its first result is due, or neither. */
	type Activity = number | 'starting' | undefined;

	let {
		failure,
		notice,
		compile,
		lint,
		types,
		version,
	}: {
		failure: string;
		notice: { text: string; undo?: () => void } | undefined;
		compile: Activity;
		lint: Activity;
		types: Activity;
		/** The version of Svelte that the compiler reproduces. */
		version: string | undefined;
	} = $props();

	const milliseconds = (value: number) => `${value < 10 ? value.toFixed(1) : Math.round(value)} ms`;
</script>

{#snippet tool(name: string, activity: Activity)}
	<div>
		<dt>{name}</dt>
		<dd>
			{#if activity === 'starting'}
				<Spinner />
				<span>Starting…</span>
			{:else}
				{activity === undefined ? '–' : milliseconds(activity)}
			{/if}
		</dd>
	</div>
{/snippet}

<div class="status">
	<div aria-live="polite">
		{#if failure}
			<strong class="failed">{failure}</strong>
		{:else if notice}
			{notice.text}
			{#if notice.undo}<button type="button" onclick={notice.undo}>Undo</button>{/if}
		{/if}
	</div>
	<dl>
		{@render tool('Compile', compile)}
		{@render tool('Lint', lint)}
		{@render tool('Types', types)}
		{#if version}
			<div class="version">
				<dt>Svelte</dt>
				<dd>{version}</dd>
			</div>
		{/if}
	</dl>
</div>

<style>
	button {
		border: 0;
		color: inherit;
		background: none;
		font: inherit;
		cursor: pointer;
	}

	.status {
		display: flex;
		gap: 1rem;
		justify-content: space-between;
		min-height: 1.9rem;
		padding: 0.25rem 1rem;
		border-top: 1px solid var(--line);
		color: var(--muted);
		font-size: 0.8rem;

		button {
			color: var(--link);
			text-decoration: underline;
		}

		dl,
		dl div {
			display: flex;
			gap: 0.35rem;
			margin: 0;
			white-space: nowrap;
		}

		dl {
			gap: 1rem;
		}

		dd {
			margin: 0;
			color: var(--fg);
			font-variant-numeric: tabular-nums;
		}
	}

	.failed {
		color: var(--error);
	}

	@media (max-width: 50rem) {
		.version {
			display: none !important;
		}
	}
</style>
