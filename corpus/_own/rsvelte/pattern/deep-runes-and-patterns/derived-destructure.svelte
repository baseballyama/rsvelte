<script>
let { a: { b = 1, c = b } = {}, d: [e, f = e] = [] } = $derived(foo());
let { x, y: [z] } = $derived.by(() => foo());
let { p, q: [r] = [1] } = $derived.deep(foo());
let { s } = $derived.deep(p);
</script>
{b}{c}{e}{f}{x}{z}{p}{r}{s}