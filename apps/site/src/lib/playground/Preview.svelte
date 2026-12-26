<script lang="ts">
	import { frameDocument, type FrameInput, type FrameMessage, type Level } from './frame.ts';

	type Entry = {
		level: Level;
		text: string;
		count: number;
		/** The entries of a console group. */
		group?: { collapsed: boolean; entries: Entry[] };
	};

	let {
		input,
		busy = false,
	}: {
		/** The modules to run; a new value starts a new frame. */
		input: FrameInput | undefined;
		/** Whether a pointer drags over the frame, which would swallow its events. */
		busy?: boolean;
	} = $props();

	const LIMIT = 500;

	let entries: Entry[] = $state([]);
	let failure = $state('');
	let open = $state(true);
	let run = $state(0);

	export function restart() {
		run++;
	}

	// The entries of each group that has not ended, from the outermost.
	let groups: Entry[][] = [];

	function clear() {
		entries = [];
		groups = [];
	}

	function add(entry: Omit<Entry, 'count'>) {
		const list = groups.at(-1) ?? entries;
		const last = list.at(-1);
		if (
			last &&
			!last.group &&
			!entry.group &&
			last.level === entry.level &&
			last.text === entry.text
		) {
			last.count++;
			return;
		}
		list.push({ ...entry, count: 1 });
		if (list.length > LIMIT) list.splice(0, list.length - LIMIT);
	}

	function openGroup(text: string, collapsed: boolean) {
		const list = groups.at(-1) ?? entries;
		add({ level: 'log', text, group: { collapsed, entries: [] } });
		// The state's own array, which the page follows.
		groups.push(list.at(-1)!.group!.entries);
	}

	// The last frame stays on show until the new one has mounted, so an edit does not flash.
	function frames(stage: HTMLElement) {
		void run;
		if (!input) return;
		const next = document.createElement('iframe');
		next.title = 'Preview';
		next.setAttribute(
			'sandbox',
			'allow-scripts allow-forms allow-modals allow-pointer-lock allow-popups allow-popups-to-escape-sandbox',
		);
		next.srcdoc = frameDocument;
		next.className = 'next';
		const modules = input;
		let started = false;

		// The console and the failure change with the frame, not before.
		function start() {
			if (started) return;
			started = true;
			clear();
			failure = '';
		}
		function show() {
			for (const frame of stage.querySelectorAll('iframe')) if (frame !== next) frame.remove();
			next.className = '';
		}
		function receive({ source, data }: MessageEvent<FrameMessage>) {
			if (source !== next.contentWindow) return;
			if (data.kind === 'loaded') {
				next.contentWindow?.postMessage(modules, '*');
				return;
			}
			start();
			switch (data.kind) {
				case 'console':
					return add({ level: data.level, text: data.text });
				case 'group':
					return openGroup(data.text, data.collapsed);
				case 'groupEnd':
					groups.pop();
					return;
				case 'clear':
					return clear();
				case 'mounted':
					return show();
				case 'failure':
					failure = data.message;
					show();
			}
		}
		window.addEventListener('message', receive);
		stage.append(next);
		return () => {
			window.removeEventListener('message', receive);
			// A frame that never mounted has nothing to keep on show.
			if (next.className === 'next') next.remove();
		};
	}

	/** Keeps the newest entry in view, unless the reader scrolled up. */
	function follow(list: HTMLElement) {
		void entries.length;
		if (list.scrollHeight - list.scrollTop - list.clientHeight < 80)
			list.scrollTop = list.scrollHeight;
	}
</script>

{#snippet list(shown: Entry[])}
	{#each shown as entry, i (i)}
		{#if entry.group}
			<details class="entry" open={!entry.group.collapsed}>
				<summary>{entry.text}</summary>
				{@render list(entry.group.entries)}
			</details>
		{:else}
			<div class={['entry', entry.level]}>
				{#if entry.count > 1}<span class="count">{entry.count}</span>{/if}
				<pre>{entry.text}</pre>
			</div>
		{/if}
	{/each}
{/snippet}

<div class="preview">
	<div class={['stage', { busy }]} {@attach frames}></div>

	{#if failure}
		<div class="failure" role="alert">
			<strong>The component threw an error</strong>
			<pre>{failure}</pre>
		</div>
	{/if}

	<section class="console" aria-label="Console">
		<div class="heading">
			<button type="button" aria-expanded={open} onclick={() => (open = !open)}>
				<svg viewBox="0 0 12 12" aria-hidden="true"><path d="M4 2.5 8 6l-4 3.5" /></svg>
				Console
				{#if entries.length}<span class="count">{entries.length}</span>{/if}
			</button>
			{#if entries.length}
				<button type="button" onclick={clear}>Clear</button>
			{/if}
		</div>
		{#if open && entries.length}
			<div class="entries" role="log" {@attach follow}>
				{@render list(entries)}
			</div>
		{/if}
	</section>
</div>

<style>
	.preview {
		display: flex;
		flex-direction: column;
		height: 100%;
	}

	.stage {
		position: relative;
		flex: 1;
		min-height: 0;

		&.busy {
			pointer-events: none;
		}

		:global(iframe) {
			position: absolute;
			inset: 0;
			width: 100%;
			height: 100%;
			border: 0;
			background: var(--bg);
		}

		:global(iframe.next) {
			visibility: hidden;
		}
	}

	pre {
		margin: 0;
		padding: 0;
		border-radius: 0;
		background: none;
		font-family: var(--code-font);
		font-size: 0.78rem;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	.failure {
		max-height: 40%;
		overflow: auto;
		padding: 0.7rem 1rem;
		border-top: 2px solid var(--error);
		background: var(--error-soft);
		font-size: 0.85rem;
	}

	.console {
		flex: none;
		border-top: 1px solid var(--line);
	}

	.heading {
		display: flex;
		justify-content: space-between;
		padding: 0 0.35rem;
		background: var(--chrome);

		button {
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

			&:hover {
				color: var(--fg);
			}
		}

		svg {
			width: 0.75rem;
			fill: none;
			stroke: currentColor;
			stroke-width: 1.5;
			transition: rotate 0.15s;
		}

		[aria-expanded='true'] svg {
			rotate: 90deg;
		}
	}

	.count {
		padding: 0 0.4rem;
		border-radius: 1rem;
		color: var(--fg);
		background: var(--line);
		font-size: 0.7rem;
		line-height: 1.5;
	}

	.entries {
		max-height: 13rem;
		overflow: auto;
	}

	details.entry {
		display: block;
	}

	summary {
		color: var(--muted);
		font-family: var(--code-font);
		font-size: 0.78rem;
		cursor: pointer;
	}

	.entry {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		padding: 0.3rem 1rem;
		border-top: 1px solid var(--line);

		.entry {
			border-top: 0;
		}

		&.error {
			background: var(--error-soft);
		}

		&.warn {
			background: var(--warning-soft);
		}

		&.debug {
			color: var(--muted);
		}
	}
</style>
