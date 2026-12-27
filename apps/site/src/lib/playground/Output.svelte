<script lang="ts">
	import Code from './Code.svelte';
	import Preview from './Preview.svelte';
	import Spinner from './Spinner.svelte';
	import SyntaxTree from './SyntaxTree.svelte';
	import type { Compiler } from './compiler.ts';
	import type { FrameInput } from './frame.ts';
	import type { Position, Problem } from './problems.ts';
	import { kindOf, type FileResult, type ProjectFile } from './project.ts';
	import type { SourceRange } from './syntax-tree.ts';

	const outputs = [
		{ id: 'preview', label: 'Preview' },
		{ id: 'client', label: 'Client JS' },
		{ id: 'server', label: 'Server JS' },
		{ id: 'stylesheet', label: 'CSS' },
		{ id: 'tree', label: 'AST' },
	] as const;

	let {
		compiler,
		file,
		result,
		input,
		firstError,
		failed,
		busy,
		selection,
		onpoint,
		onselect,
		onshow,
	}: {
		/** The compiler, once it has loaded. */
		compiler: Compiler | undefined;
		/** The file in the editor. */
		file: ProjectFile;
		/** What the last build made of the file. */
		result: FileResult | undefined;
		/** The modules of the preview, once a build succeeded. */
		input: FrameInput | undefined;
		/** The error that keeps the preview from running. */
		firstError: { name: string; problem: Problem } | undefined;
		/** Whether the compiler stopped. */
		failed: boolean;
		/** Whether a pointer drags the seam. */
		busy: boolean;
		/** What the editor selects. */
		selection: SourceRange | undefined;
		/** A node of the syntax tree is under the pointer, or none is. */
		onpoint: (range: SourceRange | undefined) => void;
		/** The reader asks for the source of a node. */
		onselect: (range: SourceRange) => void;
		onshow: (name: string, position: Position) => void;
	} = $props();

	let output: (typeof outputs)[number]['id'] = $state('preview');
	let preview: Preview | undefined = $state();
	/** The syntax tree of one text of a file; without a root, the text has a syntax error. */
	let parsed: (ProjectFile & { root?: object }) | undefined = $state.raw();
	let pointed: SourceRange | undefined = $state.raw();

	const outputText = $derived(
		output === 'preview' || output === 'tree' ? undefined : result?.[output],
	);
	/** Whether the syntax tree on show belongs to the text in the editor. */
	const treeIsCurrent = $derived(parsed?.name === file.name && parsed.text === file.text);

	$effect(() => {
		const target = compiler;
		if (output !== 'tree' || !target || kindOf(file.name) !== 'component') return;
		const source = $state.snapshot(file);
		let stale = false;
		const timer = setTimeout(async () => {
			let root: object | undefined;
			try {
				root = await target.parse(source);
			} catch {
				// The build reports the error.
			}
			if (!stale) parsed = { ...source, root };
		}, 120);
		return () => {
			stale = true;
			clearTimeout(timer);
		};
	});

	$effect(() => onpoint(output === 'tree' && treeIsCurrent ? pointed : undefined));
</script>

<div class="column">
	<div class="bar">
		<div class="outputs" role="group" aria-label="Output">
			{#each outputs as option (option.id)}
				<button
					type="button"
					aria-pressed={output === option.id}
					onclick={() => (output = option.id)}
				>
					{option.label}
				</button>
			{/each}
		</div>
		{#if output === 'preview'}
			<button
				type="button"
				class="restart"
				aria-label="Restart the preview"
				title="Restart the preview"
				onclick={() => preview?.restart()}
			>
				<svg viewBox="0 0 16 16" aria-hidden="true">
					<path d="M13 8a5 5 0 1 1-1.6-3.7M13 2v3h-3" />
				</svg>
			</button>
		{/if}
	</div>
	<div class="body">
		<!-- The preview keeps running behind the other outputs. -->
		<div class={['layer', { hidden: output !== 'preview' }]}>
			<div class={['running', { stale: firstError }]}>
				<Preview bind:this={preview} {input} {busy} />
			</div>
			{#if firstError}
				<div class="blocked" role="status">
					<p>Fix the error to update the preview.</p>
					<button type="button" onclick={() => onshow(firstError.name, firstError.problem.start)}>
						<span class="message">{firstError.problem.message}</span>
						<span class="place">
							{firstError.name}:{firstError.problem.start.line}:{firstError.problem.start.column}
						</span>
					</button>
				</div>
			{:else if !input && !failed}
				<div class="starting" role="status">
					<strong>
						<Spinner />
						{compiler ? 'Compiling the project…' : 'Starting rsvelte…'}
					</strong>
					<p>
						The tools run in this page, so they download first. The preview appears as soon as the
						compiler is ready. Lint and the type check follow.
					</p>
				</div>
			{/if}
		</div>
		{#if output === 'tree'}
			{#if kindOf(file.name) !== 'component'}
				<p class="empty">{file.name} is not a component, so it has no Svelte syntax tree.</p>
			{:else if parsed?.name !== file.name}
				<p class="empty">Parsing {file.name}…</p>
			{:else if !parsed.root}
				<p class="empty">Fix the error in {file.name} to see its syntax tree.</p>
			{:else}
				<SyntaxTree
					root={parsed.root}
					selection={treeIsCurrent ? selection : undefined}
					onpoint={(range) => (pointed = range)}
					{onselect}
				/>
			{/if}
		{:else if output !== 'preview'}
			{#if outputText === undefined}
				<p class="empty">
					{#if result?.problems.some(({ severity }) => severity === 'error')}
						Fix the error in {file.name} to see its output.
					{:else if output === 'stylesheet'}
						{file.name} has no styles.
					{:else}
						{file.name} has no JavaScript output.
					{/if}
				</p>
			{:else}
				<Code
					value={outputText}
					file={output === 'stylesheet' ? 'output.css' : 'output.js'}
					label="Output for {file.name}"
					readonly
				/>
			{/if}
		{/if}
	</div>
</div>

<style>
	button {
		border: 0;
		color: inherit;
		background: none;
		font: inherit;
		cursor: pointer;
	}

	.column {
		display: flex;
		flex-direction: column;
		height: 100%;
	}

	.bar {
		display: flex;
		flex: none;
		height: 2.5rem;
		border-bottom: 1px solid var(--line);
	}

	.body {
		position: relative;
		flex: 1;
		min-height: 0;
		background: var(--bg);
	}

	.outputs {
		display: flex;
	}

	.outputs button {
		padding: 0 0.9rem;
		color: var(--muted);
		font-size: 0.85rem;
		white-space: nowrap;

		&:hover {
			color: var(--fg);
		}

		&[aria-pressed='true'] {
			color: var(--fg);
			background: var(--bg);
			box-shadow: inset 0 2px var(--link);
		}
	}

	.restart {
		margin-left: auto;
		padding: 0 0.8rem;
		color: var(--muted);

		&:hover {
			color: var(--fg);
		}

		svg {
			display: block;
			width: 1rem;
			fill: none;
			stroke: currentColor;
			stroke-width: 1.5;
		}
	}

	.layer,
	.running {
		height: 100%;
	}

	.layer {
		display: flex;
		position: relative;
		flex-direction: column;
	}

	.running {
		flex: 1;
		min-height: 0;
		transition: opacity 0.15s;

		&.stale {
			opacity: 0.35;
		}
	}

	.hidden {
		display: none;
	}

	.blocked {
		flex: none;
		padding: 0.7rem 1rem;
		border-top: 2px solid var(--error);
		background: var(--error-soft);
		font-size: 0.85rem;

		p {
			margin: 0;
			font-weight: 600;
		}

		button {
			display: flex;
			flex-wrap: wrap;
			gap: 0 0.75rem;
			padding: 0;
			text-align: left;
		}
	}

	.starting {
		position: absolute;
		inset: 0;
		display: grid;
		place-content: center;
		justify-items: center;
		padding: 1.5rem;
		text-align: center;

		strong {
			display: flex;
			gap: 0.6rem;
			align-items: center;
		}

		p {
			max-width: 26rem;
			margin: 0.5rem 0 0;
			color: var(--muted);
			font-size: 0.85rem;
			line-height: 1.6;
		}
	}

	.empty {
		position: absolute;
		inset: 0;
		display: grid;
		place-content: center;
		margin: 0;
		padding: 1rem;
		color: var(--muted);
		text-align: center;
	}

	.place {
		color: var(--muted);
	}

	.message {
		overflow-wrap: anywhere;
	}
</style>
