<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import Code from '#lib/playground/Code.svelte';
	import FileTabs from '#lib/playground/FileTabs.svelte';
	import Panel from '#lib/playground/Panel.svelte';
	import Preview from '#lib/playground/Preview.svelte';
	import Split from '#lib/playground/Split.svelte';
	import { Compiler } from '#lib/playground/compiler.ts';
	import { examples } from '#lib/playground/examples.ts';
	import type { FrameInput } from '#lib/playground/frame.ts';
	import type { Runtime } from '#lib/playground/link.ts';
	import type { Position } from '#lib/playground/problems.ts';
	import { ENTRY, type Build, type ProjectFile } from '#lib/playground/project.ts';
	import { decodeProject, encodeProject } from '#lib/playground/share.ts';

	const outputs = [
		{ id: 'preview', label: 'Preview' },
		{ id: 'client', label: 'Client JS' },
		{ id: 'server', label: 'Server JS' },
		{ id: 'stylesheet', label: 'CSS' },
	] as const;

	const copy = (files: ProjectFile[]) => files.map((file) => ({ ...file }));

	let files = $state(copy(examples[0]!.files));
	let current = $state(ENTRY);
	/** Counts the opened projects, so each one starts with a fresh editor. */
	let project = $state(0);
	let output: (typeof outputs)[number]['id'] = $state('preview');
	let view: 'left' | 'right' = $state('left');
	let dragging = $state(false);

	let compiler: Compiler | undefined = $state.raw();
	let loaded: { runtime: Runtime; version: string } | undefined = $state.raw();
	let build: Build | undefined = $state.raw();
	let input: FrameInput | undefined = $state.raw();
	let pulse = $state(0);
	let failure = $state('');
	let notice: { text: string; undo?: () => void } | undefined = $state();

	let editor: Code | undefined = $state();
	let preview: Preview | undefined = $state();
	/** The project in the address, so that the page does not open its own changes. */
	let address = '';

	const file = $derived(files.find(({ name }) => name === current) ?? files[0]!);
	const result = $derived(build?.files[current]);
	const problems = $derived(
		Object.fromEntries(
			Object.entries(build?.files ?? {}).map(([name, found]) => [name, found.problems]),
		),
	);
	const listed = $derived(
		files.flatMap(({ name }) => (problems[name] ?? []).map((problem) => ({ name, problem }))),
	);
	const firstError = $derived(listed.find(({ problem }) => problem.severity === 'error'));
	const outputText = $derived(output === 'preview' ? undefined : result?.[output]);

	onMount(() => {
		const started = new Compiler();
		void load(started);
		void openAddress();
		return () => started.stop();
	});

	async function load(started: Compiler) {
		try {
			loaded = await started.loaded;
			compiler = started;
		} catch (error) {
			failure = `rsvelte did not load: ${describe(error)}`;
		}
	}

	const describe = (error: unknown) => (error instanceof Error ? error.message : String(error));

	function open(next: ProjectFile[]) {
		files = copy(next);
		current = ENTRY;
		notice = undefined;
		project++;
	}

	async function openAddress() {
		const encoded = location.hash.slice(1);
		if (encoded === address) return;
		address = encoded;
		if (!encoded) return open(examples[0]!.files);
		const shared = await decodeProject(encoded);
		if (shared) open(shared);
		else notice = { text: 'This link is damaged, so the playground opened an example.' };
	}

	async function openExample(select: HTMLSelectElement) {
		const example = examples[Number(select.value)];
		select.value = '';
		if (!example) return;
		address = await encodeProject(example.files);
		// A new history entry, so Back returns to the project before.
		await goto(resolve(`/playground#${address}`), { shallow: true });
		open(example.files);
	}

	$effect(() => {
		const sources = $state.snapshot(files);
		const target = compiler;
		if (!target) return;
		let stale = false;
		// Waits for a pause in typing, because each run restarts the preview.
		const timer = setTimeout(
			async () => {
				try {
					const next = await target.build(sources);
					if (stale) return;
					failure = '';
					build = next;
					if (next.modules) run(next.modules);
				} catch (error) {
					if (!stale) failure = `rsvelte stopped: ${describe(error)}`;
				}
			},
			build ? 120 : 0,
		);
		return () => {
			stale = true;
			clearTimeout(timer);
		};
	});

	function run(modules: Record<string, string>) {
		const { runtime } = loaded!;
		const next = { names: runtime.entries, modules: { ...runtime.modules, ...modules } };
		// A new comment or a space can leave the output as it was.
		if (JSON.stringify(next) === JSON.stringify(input)) return;
		input = next;
		pulse++;
	}

	// The address holds the project, so a reload and a copied link both open it.
	$effect(() => {
		const sources = $state.snapshot(files);
		let stale = false;
		const timer = setTimeout(async () => {
			const encoded = await encodeProject(sources);
			const untouched = !address && encoded === (await encodeProject(examples[0]!.files));
			if (stale || untouched || encoded === address) return;
			address = encoded;
			await goto(resolve(`/playground#${encoded}`), { shallow: true, replace: true });
		}, 400);
		return () => {
			stale = true;
			clearTimeout(timer);
		};
	});

	async function copyLink() {
		address = await encodeProject($state.snapshot(files));
		await goto(resolve(`/playground#${address}`), { shallow: true, replace: true });
		try {
			await navigator.clipboard.writeText(location.href);
			notice = { text: 'Link copied.' };
		} catch {
			notice = { text: 'The browser blocked the clipboard. Copy the address of this page.' };
		}
	}

	async function format() {
		const target = file;
		if (!compiler || !/\.(svelte|js|ts)$/.test(target.name)) return;
		const before = target.text;
		try {
			const formatted = await compiler.format($state.snapshot(target));
			// Typing during the run wins.
			if (target.text === before) target.text = formatted;
			notice = { text: formatted === before ? 'Already formatted.' : `Formatted ${target.name}.` };
		} catch (error) {
			notice = { text: `Cannot format ${target.name}: ${describe(error)}` };
		}
	}

	function remove(name: string) {
		const index = files.findIndex((candidate) => candidate.name === name);
		const [removed] = files.splice(index, 1);
		if (current === name) current = files[index - 1]?.name ?? ENTRY;
		notice = {
			text: `Deleted ${name}.`,
			undo() {
				if (!removed || files.some((candidate) => candidate.name === name)) return;
				files.splice(index, 0, removed);
				current = name;
				notice = undefined;
			},
		};
	}

	function show(name: string, position: Position) {
		current = name;
		view = 'left';
		// After the editor shows the file.
		setTimeout(() => editor?.reveal(position));
	}

	const milliseconds = (value: number) => `${value < 10 ? value.toFixed(1) : Math.round(value)} ms`;

	$effect(() => {
		if (!notice || notice.undo) return;
		const timer = setTimeout(() => (notice = undefined), 4000);
		return () => clearTimeout(timer);
	});
</script>

<svelte:head>
	<title>Playground · rsvelte</title>
	<meta
		name="description"
		content="Write a Svelte 5 project in the browser. rsvelte compiles, lints and formats it as you type."
	/>
</svelte:head>

<svelte:window
	onpopstate={openAddress}
	onhashchange={openAddress}
	onkeydown={(event) => {
		if ((event.metaKey || event.ctrlKey) && event.key === 's') {
			event.preventDefault();
			void format();
		}
	}}
/>

<div class="playground">
	<h1>Playground</h1>

	<div class="toolbar">
		<div class="examples">
			<select aria-label="Open an example" onchange={(event) => openExample(event.currentTarget)}>
				<option value="">Examples</option>
				{#each examples as example, i (example.label)}
					<option value={i}>{example.label}</option>
				{/each}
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
				disabled={!compiler}
				onclick={format}
			>
				Format
			</button>
			<button type="button" class="primary" onclick={copyLink}>Copy link</button>
		</div>
	</div>

	<div class="workspace">
		<Split {view} {pulse} bind:dragging>
			{#snippet left()}
				<div class="column">
					<div class="bar">
						<FileTabs
							names={files.map(({ name }) => name)}
							bind:current
							{problems}
							oncreate={(name) => {
								files.push({ name, text: '' });
								current = name;
							}}
							onrename={(from, to) => {
								const renamed = files.find(({ name }) => name === from);
								if (renamed) renamed.name = to;
								if (current === from) current = to;
							}}
							onremove={remove}
						/>
					</div>
					<div class="body">
						{#key project}
							<Code
								bind:this={editor}
								bind:value={file.text}
								file={file.name}
								label="Source of {file.name}"
								problems={result?.text === file.text ? result.problems : undefined}
							/>
						{/key}
					</div>
					<Panel
						label="Problems"
						count={listed.length}
						important
						empty={build
							? 'rsvelte lint found nothing to fix. It runs as you type.'
							: 'Loading rsvelte…'}
					>
						<ul class="problems">
							{#each listed as { name, problem }, i (i)}
								<li>
									<button type="button" onclick={() => show(name, problem.start)}>
										<i class={problem.severity}></i>
										<span class="message">{problem.message}</span>
										<span class="place">{name}:{problem.start.line}:{problem.start.column}</span>
										{#if problem.rule}<span class="rule">{problem.rule}</span>{/if}
									</button>
								</li>
							{/each}
						</ul>
					</Panel>
				</div>
			{/snippet}

			{#snippet right()}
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
								<Preview bind:this={preview} {input} busy={dragging} />
							</div>
							{#if firstError}
								<div class="blocked" role="status">
									<p>Fix the error to update the preview.</p>
									<button
										type="button"
										onclick={() => show(firstError.name, firstError.problem.start)}
									>
										<span class="message">{firstError.problem.message}</span>
										<span class="place">
											{firstError.name}:{firstError.problem.start.line}:{firstError.problem.start
												.column}
										</span>
									</button>
								</div>
							{:else if !input && !failure}
								<p class="empty">Loading rsvelte…</p>
							{/if}
						</div>
						{#if output !== 'preview'}
							{#if outputText === undefined}
								<p class="empty">
									{#if result?.problems.some(({ severity }) => severity === 'error')}
										Fix the error in {current} to see its output.
									{:else if output === 'stylesheet'}
										{current} has no styles.
									{:else}
										{current} has no JavaScript output.
									{/if}
								</p>
							{:else}
								<Code
									value={outputText}
									file={output === 'stylesheet' ? 'output.css' : 'output.js'}
									label="Output for {current}"
									readonly
								/>
							{/if}
						{/if}
					</div>
				</div>
			{/snippet}
		</Split>
	</div>

	<div class="status">
		<div aria-live="polite">
			{#if failure}
				<strong class="failed">{failure}</strong>
			{:else if notice}
				{notice.text}
				{#if notice.undo}<button type="button" onclick={notice.undo}>Undo</button>{/if}
			{/if}
		</div>
		{#if build && loaded}
			<dl>
				<div>
					<dt>Compile</dt>
					<dd>{milliseconds(build.compileTime)}</dd>
				</div>
				<div>
					<dt>Lint</dt>
					<dd>{milliseconds(build.lintTime)}</dd>
				</div>
				<div class="version">
					<dt>Svelte</dt>
					<dd>{loaded.version}</dd>
				</div>
			</dl>
		{/if}
	</div>
</div>

<style>
	.playground {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		height: 100%;
	}

	h1 {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: 0;
		overflow: hidden;
		clip-path: inset(50%);
	}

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
			width: 7.5rem;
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

	.workspace {
		min-height: 0;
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

	.outputs,
	.views {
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
		.views {
			display: flex;
		}

		.version {
			display: none !important;
		}
	}
</style>
