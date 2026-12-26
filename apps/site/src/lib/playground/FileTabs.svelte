<script lang="ts">
	import { ENTRY, nameProblem } from './project.ts';
	import type { Problem } from './problems.ts';

	let {
		names,
		current = $bindable(),
		problems,
		oncreate,
		onrename,
		onremove,
	}: {
		names: string[];
		current: string;
		problems: Record<string, Problem[]>;
		oncreate: (name: string) => void;
		onrename: (from: string, to: string) => void;
		onremove: (name: string) => void;
	} = $props();

	/** The name in the input: a new file, or a new name for `from`. */
	let draft: { from: string | undefined; name: string } | undefined = $state();
	const mistake = $derived(
		draft &&
			nameProblem(
				draft.name,
				names.filter((name) => name !== draft?.from),
			),
	);

	function create() {
		let number = 1;
		while (names.includes(`Component${number}.svelte`)) number++;
		draft = { from: undefined, name: `Component${number}.svelte` };
	}

	function finish() {
		if (!draft || mistake) return;
		const { from, name } = draft;
		draft = undefined;
		if (from === undefined) oncreate(name);
		else if (from !== name) onrename(from, name);
	}

	// Selects the name without its extension, the part to type over.
	function select(input: HTMLInputElement) {
		input.focus();
		input.setSelectionRange(0, input.value.indexOf('.'));
	}

	function severity(name: string) {
		const found = problems[name] ?? [];
		if (found.some((problem) => problem.severity === 'error')) return 'error';
		return found.length ? 'warning' : undefined;
	}

	function keydown(event: KeyboardEvent, name: string) {
		const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
		if (step !== undefined) {
			const next = names.at((names.indexOf(name) + step) % names.length)!;
			current = next;
			const list = (event.currentTarget as HTMLElement).closest('[role=tablist]');
			list?.querySelector<HTMLElement>(`[data-name="${CSS.escape(next)}"]`)?.focus();
		} else if (name !== ENTRY && event.key === 'F2') draft = { from: name, name };
		else if (name !== ENTRY && event.key === 'Delete') onremove(name);
		else return;
		event.preventDefault();
	}
</script>

{#snippet nameInput()}
	{#if draft}
		<form
			class="naming"
			onsubmit={(event) => {
				event.preventDefault();
				finish();
			}}
		>
			<input
				bind:value={draft.name}
				{@attach select}
				aria-label="Name of the file"
				aria-invalid={mistake !== undefined}
				aria-describedby="name-problem"
				spellcheck="false"
				autocomplete="off"
				size={Math.max(draft.name.length, 8)}
				onblur={() => (mistake ? (draft = undefined) : finish())}
				onkeydown={(event) => event.key === 'Escape' && (draft = undefined)}
			/>
			{#if mistake}<p id="name-problem" role="alert">{mistake}</p>{/if}
		</form>
	{/if}
{/snippet}

<div class="files">
	<div class="tabs" role="tablist" aria-label="Files">
		{#each names as name (name)}
			{#if draft && draft.from === name}
				{@render nameInput()}
			{:else}
				<div class={['tab', { current: name === current }]} role="presentation">
					<button
						type="button"
						role="tab"
						data-name={name}
						aria-selected={name === current}
						tabindex={name === current ? 0 : -1}
						title={name === ENTRY ? 'The preview runs this component' : 'Double-click to rename'}
						onclick={() => (current = name)}
						ondblclick={() => name !== ENTRY && (draft = { from: name, name })}
						onkeydown={(event) => keydown(event, name)}
					>
						{name}
						{#if severity(name)}<i class={severity(name)}></i>{/if}
					</button>
					{#if name !== ENTRY && name === current}
						<button
							type="button"
							class="remove"
							aria-label="Delete {name}"
							onclick={() => onremove(name)}
						>
							<svg viewBox="0 0 12 12" aria-hidden="true"><path d="m3 3 6 6M9 3 3 9" /></svg>
						</button>
					{/if}
				</div>
			{/if}
		{/each}
	</div>
	{#if draft && draft.from === undefined}
		{@render nameInput()}
	{:else}
		<button type="button" class="add" aria-label="Add a file" title="Add a file" onclick={create}>
			<svg viewBox="0 0 12 12" aria-hidden="true"><path d="M6 1.5v9M1.5 6h9" /></svg>
		</button>
	{/if}
</div>

<style>
	.files,
	.tabs {
		display: flex;
		align-items: stretch;
		min-width: 0;
	}

	.files {
		flex: 1;
	}

	.tabs {
		overflow-x: auto;
		scrollbar-width: none;
	}

	.tab {
		display: flex;
		position: relative;
		flex: none;
		align-items: center;
		color: var(--muted);

		&:hover {
			color: var(--fg);
		}

		&.current {
			color: var(--fg);
			background: var(--bg);
			box-shadow: inset 0 2px var(--link);
		}

		&.current:has(.remove) [role='tab'] {
			padding-right: 0.35rem;
		}
	}

	button {
		display: flex;
		gap: 0.4rem;
		align-items: center;
		border: 0;
		color: inherit;
		background: none;
		font: inherit;
		cursor: pointer;
	}

	[role='tab'] {
		height: 100%;
		padding: 0 0.9rem;
		font-size: 0.85rem;
		white-space: nowrap;
	}

	i {
		width: 0.4rem;
		height: 0.4rem;
		border-radius: 50%;
		background: var(--warning);

		&.error {
			background: var(--error);
		}
	}

	svg {
		width: 0.75rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.5;
	}

	.remove {
		margin-right: 0.4rem;
		padding: 0.25rem;
		border-radius: 4px;
		color: var(--muted);

		&:hover {
			color: var(--fg);
			background: var(--line);
		}
	}

	.add {
		flex: none;
		padding: 0 0.8rem;
		color: var(--muted);

		&:hover {
			color: var(--fg);
		}
	}

	.naming {
		display: flex;
		position: relative;
		flex: none;
		align-items: center;
		padding: 0 0.4rem;

		input {
			padding: 0.2rem 0.45rem;
			border: 1px solid var(--link);
			border-radius: 4px;
			color: var(--fg);
			background: var(--bg);
			font: inherit;
			font-size: 0.85rem;
		}

		p {
			position: absolute;
			z-index: 2;
			top: calc(100% + 0.25rem);
			left: 0.4rem;
			margin: 0;
			padding: 0.35rem 0.6rem;
			border-radius: 4px;
			color: var(--fg);
			background: var(--error-soft);
			font-size: 0.8rem;
			white-space: nowrap;
		}
	}
</style>
