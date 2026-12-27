<script>
let { a: { b = 1, c = b } = {}, d: [e, f = e] = [], ...g } = $state(foo());
let [h, { i } = { i: h }] = $state.raw(bar());
function up() { b++; e = 2; h = 3; i = {}; }
</script>
<button onclick={up}>{b}{c}{e}{f}{h}{i}{g.x}</button>