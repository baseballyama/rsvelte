<script>
	let { value } = $props();
</script>

{#snippet a(x = (1), y = (value), z = ((value.b)))}{x}{y}{z}{/snippet}
{#snippet b({ x = (value), y = (1, 2) }, [z = (value.c)])}{x}{y}{z}{/snippet}
{@render a()}
{@render b({}, [])}
