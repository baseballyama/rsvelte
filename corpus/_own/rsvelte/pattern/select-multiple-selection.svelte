<script>
	let { many = false, chosen = $bindable([]) } = $props();
	let several = $state([]);
	let one = $state({ id: 1 });
	let raw = $state.raw([]);
	let checked = $state([]);
	let kind = $state('checkbox');
	let holder = $state({ value: [] });
</script>

<select multiple bind:value={several}><option value={one}>a</option></select>
<select bind:value={one}><option value={one}>a</option></select>
<select multiple bind:value={raw}><option value={one}>a</option></select>
<select multiple bind:value={chosen}><option value={one}>a</option></select>
<select multiple bind:value={holder.value}><option value={one}>a</option></select>

<input type="checkbox" value={one} bind:group={checked} />
<input type="radio" value={one} bind:group={checked} />
<input {...{ type: kind }} value={one} bind:group={checked} />

<select multiple={many} value={several}><option value={one}>a</option></select>
<select multiple={several.length > 1 && kind.startsWith('c')}><option>a</option></select>
<select multiple={true}><option>a</option></select>
<select multiple={false}><option>a</option></select>
