<script>
let o = $state({});
</script>
<svelte:window bind:focused={o.a} /><svelte:body bind:focused={() => o.c, (v) => (o.c = v)} bind:clientWidth={o.w} />