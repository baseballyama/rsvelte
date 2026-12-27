<script>
	let { options, value = $bindable(), children, ...rest } = $props();
</script>

<select {...rest} bind:value>
	{#each options as option (option)}
		<option value={option}>{option}</option>
	{/each}
</select>

<select {...rest} multiple={false} class="narrow"></select>

<svg><select {...rest}></select></svg>

<optgroup {...rest}>
	{@render children?.()}
</optgroup>
