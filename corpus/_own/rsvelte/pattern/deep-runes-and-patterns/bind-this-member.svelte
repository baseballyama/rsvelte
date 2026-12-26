<script>
let o = $state({ a: {} });
let p = {};
</script>
<div bind:this={o.a.b}></div><Foo bind:this={p.x[o.i]} />{#each o.l as item, i}<div bind:this={p.y[i].z}></div>{/each}