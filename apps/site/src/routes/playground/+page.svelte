<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import Code from '#lib/playground/Code.svelte';
	import FileTabs from '#lib/playground/FileTabs.svelte';
	import Preview from '#lib/playground/Preview.svelte';
	import ProblemList from '#lib/playground/ProblemList.svelte';
	import Split from '#lib/playground/Split.svelte';
	import Spinner from '#lib/playground/Spinner.svelte';
	import StatusBar from '#lib/playground/StatusBar.svelte';
	import SyntaxTree from '#lib/playground/SyntaxTree.svelte';
	import Toolbar from '#lib/playground/Toolbar.svelte';
	import { Checker, type Report } from '#lib/playground/checker.ts';
	import { Compiler } from '#lib/playground/compiler.ts';
	import { examples, type Example } from '#lib/playground/examples.ts';
	import type { FrameInput } from '#lib/playground/frame.ts';
	import type { Runtime } from '#lib/playground/link.ts';
	import { mergeProblems, type Position, type Problem } from '#lib/playground/problems.ts';
	import { ENTRY, kindOf, type Build, type ProjectFile } from '#lib/playground/project.ts';
	import { decodeProject, encodeProject } from '#lib/playground/share.ts';
	import type { SourceRange } from '#lib/playground/syntax-tree.ts';

	const outputs = [
		{ id: 'preview', label: 'Preview' },
		{ id: 'client', label: 'Client JS' },
		{ id: 'server', label: 'Server JS' },
		{ id: 'stylesheet', label: 'CSS' },
		{ id: 'tree', label: 'AST' },
	] as const;

	const copy = (files: ProjectFile[]) => files.map((file) => ({ ...file }));

	const same = (a: ProjectFile[], b: ProjectFile[]) =>
		a.length === b.length &&
		a.every(({ name, text }, i) => name === b[i]!.name && text === b[i]!.text);

	let opened: Example | undefined = $state.raw(examples[0]);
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
	let checker: Checker | undefined;
	let reports: { lint?: Report; types?: Report } = $state.raw({});
	let input: FrameInput | undefined = $state.raw();
	let failure = $state('');
	let checkFailure = $state('');
	let notice: { text: string; undo?: () => void } | undefined = $state();

	/** The syntax tree of one text of a file; without a root, the text has a syntax error. */
	let parsed: (ProjectFile & { root?: object }) | undefined = $state.raw();
	let selection: SourceRange | undefined = $state.raw();
	let pointed: SourceRange | undefined = $state.raw();

	let editor: Code | undefined = $state();
	let preview: Preview | undefined = $state();
	/** The project in the address, so that the page does not open its own changes. */
	let address = '';

	const file = $derived(files.find(({ name }) => name === current) ?? files[0]!);
	const result = $derived(build?.files[current]);
	const hasError = (reported: Problem[]) => reported.some(({ severity }) => severity === 'error');

	/** What the tools found in a file; `text` leaves out a report about an older text. */
	function problemsOf(name: string, text?: string): Problem[] {
		const compiled = build?.files[name]?.problems ?? [];
		// After an error, no check runs, and the last reports are out of date.
		const checks = [
			hasError(compiled) ? undefined : reports.lint,
			build?.modules ? reports.types : undefined,
		]
			.map((report) => report?.files[name])
			.filter((checked) => text === undefined || checked?.text === text);
		return mergeProblems([...compiled, ...checks.flatMap((checked) => checked?.problems ?? [])]);
	}

	const problems = $derived(Object.fromEntries(files.map(({ name }) => [name, problemsOf(name)])));
	const listed = $derived(
		files.flatMap(({ name }) => (problems[name] ?? []).map((problem) => ({ name, problem }))),
	);
	/** The error that keeps the preview from running, which a type error does not. */
	const firstError = $derived(
		build && !build.modules
			? listed.find(({ problem }) => problem.severity === 'error')
			: undefined,
	);
	/** What the tools found in the text the editor shows. */
	const marked = $derived(result?.text === file.text ? problemsOf(current, file.text) : undefined);
	const outputText = $derived(
		output === 'preview' || output === 'tree' ? undefined : result?.[output],
	);
	const edited = $derived(opened !== undefined && !same(files, opened.files));
	/** Whether the syntax tree on show belongs to the text in the editor. */
	const treeIsCurrent = $derived(parsed?.name === file.name && parsed.text === file.text);

	/** The time of a check, or that its first result is due; a check does not run after an error. */
	function activity(report: Report | undefined, blocked: boolean) {
		if (blocked || failure || checkFailure) return undefined;
		return report?.time ?? 'starting';
	}

	onMount(() => {
		const started = new Compiler();
		checker = new Checker({
			report(kind, report) {
				reports = { ...reports, [kind]: report };
				checkFailure = '';
			},
			failure: (message) => (checkFailure = `The checks stopped: ${message}`),
		});
		void load(started);
		void openAddress();
		return () => {
			started.stop();
			checker?.stop();
		};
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
		opened = examples.find((example) => same(example.files, next));
		files = copy(next);
		current = ENTRY;
		reports = {};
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

	async function openExample({ files: next }: Example) {
		address = await encodeProject(next);
		// A new history entry, so Back returns to the project before.
		await goto(resolve(`/playground#${address}`), { shallow: true });
		open(next);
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
					checker?.check({
						lint: sources.filter(({ name }) => !hasError(next.files[name]?.problems ?? [])),
						types: next.modules && sources,
					});
				} catch (error) {
					if (!stale) failure = `rsvelte stopped: ${describe(error)}`;
				}
			},
			// Untracked, because a finished build must not start the next one.
			untrack(() => build) ? 120 : 0,
		);
		return () => {
			stale = true;
			clearTimeout(timer);
		};
	});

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

	function run(modules: Record<string, string>) {
		const { runtime } = loaded!;
		const next = { names: runtime.entries, modules: { ...runtime.modules, ...modules } };
		// A new comment or a space can leave the output as it was.
		if (JSON.stringify(next) === JSON.stringify(input)) return;
		input = next;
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
		notice = { text: `Formatting ${target.name}…` };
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
		content="Write a Svelte 5 project in the browser. rsvelte compiles, lints and type checks it as you type."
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

	<Toolbar
		bind:view
		{opened}
		{edited}
		ready={compiler !== undefined}
		onopen={openExample}
		onformat={format}
		onshare={copyLink}
	/>

	<div class="workspace">
		<Split {view} bind:dragging>
			{#snippet left()}
				<div class="column">
					<div class="bar">
						<FileTabs
							names={files.map(({ name }) => name)}
							bind:current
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
								problems={marked}
								pointed={output === 'tree' && treeIsCurrent ? pointed : undefined}
								bind:selection
							/>
						{/key}
					</div>
					<ProblemList
						{listed}
						loading={!build}
						checking={!(reports.lint && reports.types) && !checkFailure}
						onselect={show}
					/>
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
								<div class="starting" role="status">
									<strong>
										<Spinner />
										{compiler ? 'Compiling the project…' : 'Starting rsvelte…'}
									</strong>
									<p>
										The tools run in this page, so they download first. The preview appears as soon
										as the compiler is ready. Lint and the type check follow.
									</p>
								</div>
							{/if}
						</div>
						{#if output === 'tree'}
							{#if kindOf(current) !== 'component'}
								<p class="empty">{current} is not a component, so it has no Svelte syntax tree.</p>
							{:else if parsed?.name !== current}
								<p class="empty">Parsing {current}…</p>
							{:else if !parsed.root}
								<p class="empty">Fix the error in {current} to see its syntax tree.</p>
							{:else}
								<SyntaxTree
									root={parsed.root}
									selection={treeIsCurrent ? selection : undefined}
									onpoint={(range) => (pointed = range)}
									onselect={(range) => {
										view = 'left';
										// After a narrow window shows the editor.
										setTimeout(() => editor?.select(range));
									}}
								/>
							{/if}
						{:else if output !== 'preview'}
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

	<StatusBar
		failure={failure || checkFailure}
		{notice}
		compile={failure ? undefined : (build?.compileTime ?? 'starting')}
		lint={activity(reports.lint, hasError(result?.problems ?? []))}
		types={activity(reports.types, build !== undefined && !build.modules)}
		version={loaded?.version}
	/>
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
