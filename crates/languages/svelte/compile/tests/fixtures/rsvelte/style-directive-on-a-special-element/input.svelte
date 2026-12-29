<script>
	function make() {}
	let color = $state('red');
</script>

<svelte:window onclick={make} style:color={make()} />
<svelte:body style:color="a {color} b {make()}" style:width="1px" />
<svelte:document style:color />
