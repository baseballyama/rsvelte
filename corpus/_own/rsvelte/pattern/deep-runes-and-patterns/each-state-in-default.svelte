<script>
let n = $state(0);
let m = $derived(n);
</script>
<button onclick={() => n++}></button>{#each foo as { a = n, b = a, c: { d = m } = {}, e: [g = b] = [] }, i (a)}{a}{b}{d}{g}{i}{/each}