<script lang="ts">
	import SyntaxTreeNode from './SyntaxTreeNode.svelte';
	import { pathTo, type SourceRange } from './syntax-tree.ts';

	let {
		root,
		selection,
		onpoint,
		onselect,
	}: {
		root: object;
		/** What the editor selects, or nothing while the tree is older than the text. */
		selection: SourceRange | undefined;
		/** The pointer or the focus is on a node, or left it. */
		onpoint: (range: SourceRange | undefined) => void;
		onselect: (range: SourceRange) => void;
	} = $props();

	const path = $derived(selection ? pathTo(root, selection) : []);
</script>

<div class="tree" role="group" aria-label="Syntax tree">
	<SyntaxTreeNode value={root} {path} {onpoint} {onselect} />
</div>

<style>
	.tree {
		height: 100%;
		overflow: auto;
		padding: 0.6rem 0.75rem;
		font-family: var(--code-font);
		font-size: 0.78rem;
		line-height: 1.7;
	}
</style>
