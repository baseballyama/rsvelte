<script lang="ts">
	// oxlint-disable-next-line import/no-self-import -- a node holds nodes
	import SyntaxTreeNode from './SyntaxTreeNode.svelte';
	import { fieldsOf, isBranch, rangeOf, titleOf, type SourceRange } from './syntax-tree.ts';

	let {
		name,
		value,
		path,
		onpoint,
		onselect,
	}: {
		/** The field that holds the value; the root has none. */
		name?: string;
		value: unknown;
		/** The branches around the editor's selection, from the root. */
		path: object[];
		onpoint: (range: SourceRange | undefined) => void;
		onselect: (range: SourceRange) => void;
	} = $props();

	const branch = $derived(isBranch(value) ? value : undefined);
	const fields = $derived(branch ? fieldsOf(branch) : []);
	const range = $derived(branch && rangeOf(branch));
	const title = $derived(branch ? titleOf(branch) : {});
	const around = $derived(branch !== undefined && path.includes(branch));
	const selected = $derived(branch !== undefined && path.at(-1) === branch);
	// The reader can close and open it, until the selection enters or leaves.
	let open = $derived(around || name === undefined);

	const reveal = (row: HTMLElement) => row.scrollIntoView({ block: 'nearest' });
</script>

{#snippet label()}
	{#if name !== undefined}<span class="name">{name}</span>{/if}
{/snippet}

{#if !branch || fields.length === 0}
	<div class="leaf">
		{@render label()}
		{#if title.type}
			<span class="type">{title.type}</span>
		{:else if branch}
			<span class="faint">{Array.isArray(branch) ? '[]' : '{}'}</span>
		{:else}
			<span class={typeof value === 'string' ? 'string' : 'constant'}>
				{typeof value === 'string' ? JSON.stringify(value) : String(value)}
			</span>
		{/if}
	</div>
{:else}
	<details bind:open>
		<summary
			class={{ selected }}
			onpointerenter={() => onpoint(range)}
			onpointerleave={() => onpoint(undefined)}
			onfocus={() => onpoint(range)}
			onblur={() => onpoint(undefined)}
			{@attach selected && reveal}
		>
			{@render label()}
			{#if title.type}
				<span class="type">{title.type}</span>
				{#if title.detail}<span class="detail">{title.detail}</span>{/if}
			{:else if Array.isArray(branch)}
				<span class="faint">{branch.length} {branch.length === 1 ? 'item' : 'items'}</span>
			{/if}
			{#if range}
				<button
					type="button"
					title="Select it in the editor"
					onclick={(event) => {
						event.preventDefault();
						onselect(range);
					}}
				>
					{range.start}–{range.end}
				</button>
			{/if}
		</summary>
		{#if open}
			<div class="fields">
				{#each fields as [field, held] (field)}
					<SyntaxTreeNode name={field} value={held} {path} {onpoint} {onselect} />
				{/each}
			</div>
		{/if}
	</details>
{/if}

<style>
	summary,
	.leaf {
		display: flex;
		gap: 0.6rem;
		align-items: baseline;
		padding: 0 0.4rem 0 1.1rem;
		border-radius: 4px;
		white-space: nowrap;
	}

	summary {
		position: relative;
		list-style: none;
		cursor: pointer;

		&::-webkit-details-marker {
			display: none;
		}

		&::before {
			position: absolute;
			top: 0.55em;
			left: 0.3rem;
			border: 0.3em solid transparent;
			border-left-color: var(--faint);
			content: '';
			transform-origin: 25% 50%;
			transition: rotate 0.1s;
		}

		&:hover {
			background: var(--active-line);
		}

		&.selected {
			background: var(--selection);
		}
	}

	details[open] > summary::before {
		rotate: 90deg;
	}

	.fields {
		margin-left: 0.55rem;
		padding-left: 0.35rem;
		border-left: 1px solid var(--line);
	}

	.name {
		color: var(--code-attribute);
	}

	.type {
		color: var(--code-type);
		font-weight: 600;
	}

	.string {
		color: var(--code-string);
	}

	.constant {
		color: var(--code-number);
	}

	.detail {
		overflow: hidden;
		max-width: 24ch;
		text-overflow: ellipsis;
	}

	.faint {
		color: var(--muted);
	}

	button {
		margin-left: auto;
		padding: 0;
		border: 0;
		color: var(--muted);
		background: none;
		font: inherit;
		font-size: 0.72rem;
		cursor: pointer;

		&:hover {
			color: var(--link);
			text-decoration: underline;
		}
	}
</style>
