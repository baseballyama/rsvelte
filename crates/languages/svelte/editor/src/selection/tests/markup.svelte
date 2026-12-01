<script lang="ts">
	let a = $state(1);
	let items = [{ id: 1, name: 'x' }];
	let p = Promise.resolve(1);
</script>

<svelte:options runes />
<p class="x {a}" on:click={() => a++} {a} class:on style:color="red">
	{a + 1} hi
</p>
{#if a > 1}
	<b>y</b>
{:else if a}
	z
{:else}
	w
{/if}
{#each items as { id, name }, i (id)}
	<i>{name}</i>
{:else}
	none
{/each}
{#await p}
	wait
{:then v}
	{v}
{:catch e}
	{e}
{/await}
{#key a}<span>{a}</span>{/key}
{#snippet row(x: number, y)}
	<td>{x}</td>
{/snippet}
{@render row(1, 2)}
{@html '<br>'}
<svelte:element this={'div'} id="d">{#if a}{@const c = a * 2}{c}{/if}</svelte:element>
<input bind:value={a} {...{ a }} />
<!-- note -->
