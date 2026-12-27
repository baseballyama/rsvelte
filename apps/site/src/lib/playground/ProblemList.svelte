<script lang="ts">
	import Panel from './Panel.svelte';
	import type { Position, Problem } from './problems.ts';

	let {
		listed,
		loading,
		checking,
		onselect,
	}: {
		listed: { name: string; problem: Problem }[];
		/** Whether the first run of the linter has not ended. */
		loading: boolean;
		/** Whether the first lint run or type check has not ended. */
		checking: boolean;
		onselect: (name: string, position: Position) => void;
	} = $props();
</script>

<Panel
	label="Problems"
	count={listed.length}
	important
	empty={loading
		? 'Loading rsvelte…'
		: checking
			? 'The code compiles. Checking it with lint and TypeScript…'
			: 'Nothing to fix from lint, and no type errors. Both run as you type.'}
>
	<ul class="problems">
		{#each listed as { name, problem }, i (i)}
			<li>
				<button type="button" onclick={() => onselect(name, problem.start)}>
					<i class={problem.severity}></i>
					<span class="message">{problem.message}</span>
					<span class="place">{name}:{problem.start.line}:{problem.start.column}</span>
					{#if problem.rule}<span class="rule">{problem.rule}</span>{/if}
				</button>
			</li>
		{/each}
	</ul>
</Panel>

<style>
	button {
		border: 0;
		color: inherit;
		background: none;
		font: inherit;
		cursor: pointer;
	}

	.problems {
		margin: 0;
		padding: 0.25rem 0;
		font-size: 0.82rem;
		line-height: 1.5;
		list-style: none;

		button {
			display: grid;
			grid-template-columns: auto minmax(0, 1fr) auto;
			gap: 0 0.6rem;
			align-items: baseline;
			width: 100%;
			padding: 0.3rem 1rem;
			text-align: left;

			&:hover {
				background: var(--active-line);
			}
		}

		i {
			width: 0.45rem;
			height: 0.45rem;
			border-radius: 50%;
			background: var(--warning);

			&.error {
				background: var(--error);
			}
		}

		.rule {
			grid-column: 2;
		}
	}

	.place,
	.rule {
		color: var(--muted);
	}

	.message {
		overflow-wrap: anywhere;
	}
</style>
