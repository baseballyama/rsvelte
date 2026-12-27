<script>
let a = $state(0);
let x = foo($state.deep({ a }), $state.deep(1), $state.deep());
$state.deep(foo)();
$state.deep(foo.bar)(1);
$state.deep('x')();
$state.deep(foo.bar)`x`;
delete $state.deep(foo.x);
delete $state.deep((1, 2));
let y = $state.raw($state.deep([]));
let z = $derived($state.deep({ a }));
function up() { a++; y = 1; x = $state.deep(a); }
</script>
<button onclick={up} title={$state.deep(1)}>{x}{y}{z}{$state.deep({ a }).a}</button><Foo p={$state.deep({})} q={$state.deep(1)} {...$state.deep({})} />{@render foo($state.deep({}))}