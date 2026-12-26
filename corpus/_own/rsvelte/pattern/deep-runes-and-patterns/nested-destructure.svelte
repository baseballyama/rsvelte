<script>
function f() { let { a, b: { c } = {} } = $state(foo()); let [d, e = d] = $derived.deep(foo()); a = 1; c = 2; d = {}; return () => [a, c, d, e]; }
</script>
