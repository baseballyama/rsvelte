<script>
let n = $state(0);
</script>
<button onclick={() => n++}></button>{#await foo then { a = n, b = a, c: { d } = {} }}{a}{b}{d}{:catch { e = n, f: [g] = [] }}{e}{g}{/await}