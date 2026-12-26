<script>
let n = $state(0);
</script>
<button onclick={() => n++}></button>{#snippet s({ a = n, b = a } = {}, [c, { d } = { d: c }] = [], e = n, { f: { g } = {} })}{a}{b}{c}{d}{e}{g}{/snippet}{@render s()}