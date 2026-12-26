import type { ProjectFile } from './project.ts';

type Example = { label: string; files: ProjectFile[] };

/** An example with lint findings and uneven formatting, to try both tools on. */
export const untidy: Example = {
	label: 'Lint and format',
	files: [
		{
			name: 'App.svelte',
			text: `<script>
    let items = $state(['Lint', "Format"])
  let unused = 1
</script>

<ul>
{#each items as item}
    <li>{item}</li>
{/each}
</ul>

<button   onclick={()=>items.push('Compile')}>Add an item</button>

<style>
ul{padding:0}
</style>
`,
		},
	],
};

/** The projects the playground opens with. Only `untidy` has findings. */
export const examples: Example[] = [
	{
		label: 'Two components',
		files: [
			{
				name: 'App.svelte',
				text: `<script>
  import Counter from "./Counter.svelte";

  let total = $state(0);
</script>

<h1>Clicked {total} {total === 1 ? "time" : "times"}</h1>

<Counter label="Rust" onclick={() => total++} />
<Counter label="Svelte" onclick={() => total++} />

<style>
  h1 {
    margin: 0 0 1rem;
    font-size: 1.75rem;
    font-weight: 650;
  }
</style>
`,
			},
			{
				name: 'Counter.svelte',
				text: `<script>
  let { label, onclick } = $props();

  let count = $state(0);

  $inspect(label, count);

  function increment() {
    count++;
    onclick();
  }
</script>

<button type="button" onclick={increment}>
  {label}
  <b>{count}</b>
</button>

<style>
  button {
    margin-right: 0.5rem;
    padding: 0.5rem 1rem;
    border: 1px solid #b33a26;
    border-radius: 0.4rem;
    color: inherit;
    background: none;
    cursor: pointer;
  }

  button:active {
    translate: 0 1px;
  }

  b {
    margin-left: 0.5rem;
    font-variant-numeric: tabular-nums;
  }
</style>
`,
			},
		],
	},
	untidy,
	{
		label: 'Shared state in a module',
		files: [
			{
				name: 'App.svelte',
				text: `<script lang="ts">
  import { flip } from "svelte/animate";
  import { fade } from "svelte/transition";
  import { Tasks } from "./tasks.svelte.ts";

  const tasks = new Tasks(["Write a component", "Move state into a module"]);
  let title = $state("");

  function add(event: SubmitEvent) {
    event.preventDefault();
    tasks.add(title);
    title = "";
  }
</script>

<form onsubmit={add}>
  <input bind:value={title} placeholder="What is next?" aria-label="New task" />
  <button type="submit" disabled={!title.trim()}>Add</button>
</form>

<ul>
  {#each tasks.sorted as task (task.id)}
    <li animate:flip={{ duration: 200 }} transition:fade={{ duration: 150 }}>
      <label class={{ done: task.done }}>
        <input type="checkbox" bind:checked={task.done} />
        {task.title}
      </label>
    </li>
  {/each}
</ul>

<p>{tasks.remaining} left</p>

<style>
  ul {
    padding: 0;
    list-style: none;
  }

  li {
    padding: 0.35rem 0;
  }

  .done {
    opacity: 0.5;
    text-decoration: line-through;
  }
</style>
`,
			},
			{
				name: 'tasks.svelte.ts',
				text: `export class Task {
  done = $state(false);
  readonly id = crypto.randomUUID();
  readonly title: string;

  constructor(title: string) {
    this.title = title;
  }
}

export class Tasks {
  #all: Task[] = $state([]);
  remaining = $derived(this.#all.filter((task) => !task.done).length);
  sorted = $derived(
    this.#all.toSorted((a, b) => Number(a.done) - Number(b.done)),
  );

  constructor(titles: string[]) {
    this.#all = titles.map((title) => new Task(title));
  }

  add(title: string) {
    this.#all.push(new Task(title.trim()));
  }
}
`,
			},
		],
	},
	{
		label: 'Recursive component',
		files: [
			{
				name: 'App.svelte',
				text: `<script>
  import Folder from "./Folder.svelte";
  import project from "./project.json";
</script>

<Folder {...project} open />
`,
			},
			{
				name: 'Folder.svelte',
				text: `<script>
  import { slide } from "svelte/transition";
  import Folder from "./Folder.svelte";

  let { name, children = [], open = false } = $props();

  let expanded = $derived(open);
</script>

<button
  type="button"
  aria-expanded={expanded}
  onclick={() => (expanded = !expanded)}
>
  {expanded ? "▾" : "▸"}
  {name}
</button>

{#if expanded}
  <ul transition:slide={{ duration: 150 }}>
    {#each children as child (child.name)}
      <li>
        {#if child.children}
          <Folder {...child} />
        {:else}
          {child.name}
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  button {
    padding: 0.15rem 0;
    border: 0;
    color: inherit;
    background: none;
    font-weight: 600;
    cursor: pointer;
  }

  ul {
    margin: 0 0 0 0.35rem;
    padding: 0 0 0 1rem;
    border-left: 1px solid #8884;
    list-style: none;
  }

  li {
    padding: 0.15rem 0;
  }
</style>
`,
			},
			{
				name: 'project.json',
				text: `{
  "name": "my-app",
  "children": [
    {
      "name": "src",
      "children": [
        { "name": "lib", "children": [{ "name": "Button.svelte" }, { "name": "state.svelte.ts" }] },
        { "name": "App.svelte" }
      ]
    },
    { "name": "package.json" }
  ]
}
`,
			},
		],
	},
	{
		label: 'Spring that follows the pointer',
		files: [
			{
				name: 'App.svelte',
				text: `<script>
  import { Spring } from "svelte/motion";

  const position = new Spring(
    { x: 120, y: 120 },
    { stiffness: 0.08, damping: 0.25 },
  );
  const size = new Spring(24);
</script>

<svelte:window
  onpointermove={(event) =>
    (position.target = { x: event.clientX, y: event.clientY })}
  onpointerdown={() => (size.target = 60)}
  onpointerup={() => (size.target = 24)}
/>

<p>Move the pointer, then press.</p>

<svg>
  <circle cx={position.current.x} cy={position.current.y} r={size.current} />
</svg>

<style>
  svg {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  circle {
    fill: #b33a26;
  }
</style>
`,
			},
		],
	},
	{
		label: 'Package from npm',
		files: [
			{
				name: 'App.svelte',
				text: `<script>
  import confetti from "canvas-confetti";
</script>

<button type="button" onclick={() => confetti({ origin: { y: 0.7 } })}>
  Celebrate
</button>
`,
			},
		],
	},
];
