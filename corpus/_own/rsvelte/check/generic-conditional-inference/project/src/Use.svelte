<script lang="ts">
	import type { Component, ComponentProps, SvelteComponent } from 'svelte';
	import Generic from './Generic.svelte';

	type ComponentType<C> = C extends SvelteComponent ? new (...args: any[]) => C : C;

	let {
		render,
	}: {
		render: <C extends Component<any> | SvelteComponent<any>>(
			component: ComponentType<C>,
			props: ComponentProps<C>,
		) => void;
	} = $props();

	render(Generic, { rows: [1], getRowKey: (_row, index) => String(index) });
	render(Generic, { rows: 1, getRowKey: (_row, index) => String(index) });
</script>
