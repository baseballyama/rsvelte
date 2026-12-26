<script lang="ts">
	import type { Build } from './project.ts';

	let {
		failure,
		notice,
		build,
		lintTime,
		typeTime,
		version,
	}: {
		failure: string;
		notice: { text: string; undo?: () => void } | undefined;
		build: Build | undefined;
		/** Milliseconds of the last lint run. */
		lintTime: number | undefined;
		/** Milliseconds of the last type check. */
		typeTime: number | undefined;
		/** The version of Svelte that the compiler reproduces. */
		version: string | undefined;
	} = $props();

	const milliseconds = (value: number) => `${value < 10 ? value.toFixed(1) : Math.round(value)} ms`;
</script>

<div class="status">
	<div aria-live="polite">
		{#if failure}
			<strong class="failed">{failure}</strong>
		{:else if notice}
			{notice.text}
			{#if notice.undo}<button type="button" onclick={notice.undo}>Undo</button>{/if}
		{/if}
	</div>
	{#if build && version}
		<dl>
			<div>
				<dt>Compile</dt>
				<dd>{milliseconds(build.compileTime)}</dd>
			</div>
			{#if lintTime !== undefined}
				<div>
					<dt>Lint</dt>
					<dd>{milliseconds(lintTime)}</dd>
				</div>
			{/if}
			{#if typeTime !== undefined}
				<div>
					<dt>Types</dt>
					<dd>{milliseconds(typeTime)}</dd>
				</div>
			{/if}
			<div class="version">
				<dt>Svelte</dt>
				<dd>{version}</dd>
			</div>
		</dl>
	{/if}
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
