<script lang="ts">
	import { examples, type Example } from './examples.ts';

	let {
		view = $bindable(),
		opened,
		edited,
		ready,
		onopen,
		onformat,
		onshare,
	}: {
		/** The pane a narrow window shows. */
		view: 'left' | 'right';
		/** The example on show, unless the project came from a link. */
		opened: Example | undefined;
		/** Whether the project differs from the example. */
		edited: boolean;
		/** Whether the compiler has loaded. */
		ready: boolean;
		onopen: (example: Example) => void;
		onformat: () => void;
		onshare: () => void;
	} = $props();

	/** What the project is when it is not one of the examples as they come. */
	const other = $derived(
		opened ? (edited ? `${opened.label} (edited)` : undefined) : 'Project from the link',
	);
</script>

<div class="toolbar">
	<div class="examples">
		<select
			aria-label="Example"
			bind:value={() => (other ? undefined : opened), (example) => example && onopen(example)}
		>
			{#if other}<option value={undefined}>{other}</option>{/if}
			<optgroup label="Examples">
				{#each examples as example (example.label)}
					<option value={example}>{example.label}</option>
				{/each}
			</optgroup>
		</select>
		<svg viewBox="0 0 12 12" aria-hidden="true"><path d="m2.5 4.5 3.5 3.5 3.5-3.5" /></svg>
	</div>

	<div class="views" role="group" aria-label="Pane">
		<button type="button" aria-pressed={view === 'left'} onclick={() => (view = 'left')}>
			Code
		</button>
		<button type="button" aria-pressed={view === 'right'} onclick={() => (view = 'right')}>
			Result
		</button>
	</div>

	<div class="actions">
		<button
			type="button"
			title="Control+S, or Command+S on a Mac"
			disabled={!ready}
			onclick={onformat}
		>
			Format
		</button>
		<button type="button" class="primary" onclick={onshare}>Copy link</button>
	</div>
</div>

<style>
	button {
		border: 0;
		color: inherit;
		background: none;
		font: inherit;
		cursor: pointer;

		&:disabled {
			opacity: 0.5;
			cursor: default;
		}
	}

	.toolbar {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		padding: 0.5rem 0.75rem;
		border-bottom: 1px solid var(--line);
	}

	.toolbar select,
	.actions button {
		height: 2rem;
		padding: 0 0.8rem;
		border: 1px solid var(--line);
		border-radius: 6px;
		color: var(--fg);
		background: var(--bg);
		font: inherit;
		font-size: 0.85rem;
	}

	.toolbar select:hover,
	.actions button:hover:enabled {
		border-color: var(--faint);
	}

	.examples {
		position: relative;

		select {
			/* The browser's own arrow and inset do not match the buttons. */
			appearance: none;
			width: 15rem;
			max-width: 40vw;
			margin: 0;
			padding-right: 2rem;
			line-height: 1;
			text-overflow: ellipsis;
			cursor: pointer;
		}

		svg {
			position: absolute;
			top: 50%;
			right: 0.7rem;
			width: 0.75rem;
			height: 0.75rem;
			translate: 0 -50%;
			fill: none;
			stroke: var(--muted);
			stroke-width: 1.5;
			pointer-events: none;
		}
	}

	.actions {
		display: flex;
		gap: 0.5rem;
		margin-left: auto;
	}

	.actions .primary {
		border-color: var(--accent);
		color: #fff;
		background: var(--accent);

		&:hover:enabled {
			border-color: var(--accent-strong);
			background: var(--accent-strong);
		}
	}

	.views {
		display: none;
		overflow: hidden;
		border: 1px solid var(--line);
		border-radius: 6px;

		button {
			height: calc(2rem - 2px);
			padding: 0 0.8rem;
			color: var(--muted);
			font-size: 0.85rem;
		}

		[aria-pressed='true'] {
			color: var(--fg);
			background: var(--bg);
		}
	}

	@media (max-width: 50rem) {
		.views {
			display: flex;
		}
	}
</style>
