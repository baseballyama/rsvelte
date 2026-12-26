<script>
let a = $state.deep({});
let b = $derived.deep(a);
let c = $state.deep(a);
let d = $state(0);
let e = $state.deep(d);
foo(d, b);
function up(){ d++; }
</script>
{a}{b}{c}{e}