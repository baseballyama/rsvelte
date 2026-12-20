<script>
	let a = 1;
	const f = (x) => x > 1;
</script>

<div class="x">
	<p>{a > 0 ? "y" : "n"}</p>
	<button onclick={() => a++}>+</button>
	<span title="a>b">s</span>
	<input>
	<br/>
	<Foo.Bar prop={a}></Foo.Bar>
	<ul>
		<li>one
		<li>two
	</ul>
	{#if a > 1}
		<b>x</b>
	{/if}
	<em>open</em>
	<section>
		<i>t</i>
	</section>
</div>

<style>
	p > b { color: red; }
</style>
