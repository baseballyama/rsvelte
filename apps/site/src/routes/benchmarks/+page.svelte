<script lang="ts">
	import { resolve } from '$app/paths';
	import { duration, memory, speed, tasks } from '#lib/benchmarks.ts';
</script>

<svelte:head>
	<title>Benchmarks · rsvelte</title>
	<meta
		name="description"
		content="The time and the peak memory of rsvelte next to those of the official Svelte tools and other formatters"
	/>
</svelte:head>

<h1>Benchmarks</h1>

<p>
	rsvelte next to the official tools and other formatters, on two open-source Svelte projects. We
	measured in December 2026, under <a href="#conditions">these conditions</a>.
</p>

<div class="scroll">
	<table>
		<thead>
			<tr>
				<th rowspan="2">Task</th>
				<th rowspan="2">Compared with</th>
				<th colspan="3" class="group">Time</th>
				<th colspan="2" class="group">Peak memory</th>
			</tr>
			<tr>
				<th class="number">Theirs</th>
				<th class="number">rsvelte</th>
				<th class="number">Speed</th>
				<th class="number">Theirs</th>
				<th class="number">rsvelte</th>
			</tr>
		</thead>
		{#each tasks as task (task.name)}
			<tbody>
				{#each task.comparisons as comparison, index (comparison.tool)}
					<tr>
						{#if index === 0}
							<th rowspan={task.comparisons.length} scope="rowgroup">{task.name}</th>
						{/if}
						<td>{comparison.tool}</td>
						<td class="number">{duration(comparison.other.seconds)}</td>
						<td class="number">{duration(comparison.rsvelte.seconds)}</td>
						<td class="number"><strong>{speed(comparison)}</strong></td>
						<td class="number">{memory(comparison.other.megabytes)}</td>
						<td class="number">{memory(comparison.rsvelte.megabytes)}</td>
					</tr>
				{/each}
			</tbody>
		{/each}
	</table>
</div>

<p>
	<a href="https://github.com/baseballyama/rsvelte#videos">Videos in the README</a> play these runs
	in real time.
</p>

<h2 id="conditions">Conditions</h2>

<ul>
	<li>
		<strong>Machine:</strong> a c7g.4xlarge of Amazon Web Services with 16 Arm cores, Ubuntu 24.04
		and Node 26.15.1. Nothing else ran beside a command.
	</li>
	<li>
		<strong>Numbers:</strong> each is the run with the median time of five. The memory is the peak
		of all the processes that a command starts.
	</li>
	<li>
		<strong>Projects:</strong> the type check reads
		<a href="https://github.com/themesberg/flowbite-svelte"><code>flowbite-svelte</code></a>, with
		1,296 components. The others read
		<a href="https://github.com/huntabyte/shadcn-svelte"><code>shadcn-svelte</code></a>: 1,681
		components for the lint and the format, 1,678 for the compile and 697 for the build.
	</li>
	<li>
		<strong>Same work:</strong> both linters run the same 33 rules, the formatters have the same
		options, and both compilers run in runes mode.
	</li>
</ul>

<h3>Versions</h3>

<table>
	<thead>
		<tr><th>Task</th><th>rsvelte</th><th>Compared with</th></tr>
	</thead>
	<tbody>
		<tr><td>Lint</td><td>0.12.0</td><td>ESLint 10.17.0</td></tr>
		<tr>
			<td>Format check</td><td>0.13.0</td><td>
				<code>prettier</code> 3.10.3, <code>oxfmt</code> 0.84.0, <code>tidy</code> 2.2.4
			</td>
		</tr>
		<tr>
			<td>Type check</td><td>0.12.0</td><td>
				<code>svelte-check</code> 4.8.2, on TypeScript 7.1.2 and <code>tsrs</code> 7.1.0
			</td>
		</tr>
		<tr><td>Compile</td><td>0.13.0</td><td>Svelte 5.63.0</td></tr>
		<tr><td>Vite build</td><td>0.13.0</td><td>Svelte 5.63.0, both on Vite 8.1.5</td></tr>
	</tbody>
</table>

<h2 id="notes">What the numbers include</h2>

<ul>
	<li>
		<strong>Format check:</strong> the first <code>rsvelte</code> after an install starts through
		Node and takes 48 ms. The table has a later run. The clock counts in milliseconds, so the speed
		against <code>prettier</code> is approximate.
	</li>
	<li>
		<strong>Compile:</strong> the time is that of the compile alone, without the start of Node and
		the reading of files. Each component compiles once for the browser and once for the server.
		JavaScript runs on one thread, so <code>svelte/compiler</code> does too. rsvelte uses all 16
		cores, through 16 workers of Node. On one thread, as Vite calls it, rsvelte takes 708 ms and 38
		MB, and is 7.4 times as fast.
	</li>
	<li>
		<strong>Type check and Vite build:</strong> both sides also run the type checker or Vite itself,
		and the times include that.
	</li>
</ul>

<p>
	To run rsvelte on your own project, start with the <a href={resolve('/guide')}>guide</a>.
</p>

<style>
	.scroll {
		overflow-x: auto;
	}

	.group {
		text-align: center;
	}

	.number {
		text-align: right;
		white-space: nowrap;
		font-variant-numeric: tabular-nums;
	}
</style>
