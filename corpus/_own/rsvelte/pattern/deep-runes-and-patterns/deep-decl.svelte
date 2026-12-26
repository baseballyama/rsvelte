<script>
let a = $state.deep({});
let b = $state.deep(1);
let c = $state.deep();
let d = $derived.deep({ a });
let e = $derived.deep(1);
let f = $derived.deep(a);
const { g, h = g } = $state.deep({ g: 1 });
function up() { a = {}; b = 2; c = 3; d = {}; d += 1; d ??= []; e = foo; f = 3; d.x = 1; }
</script>
<button onclick={up}>{a}{b}{c}{d}{e}{f}{g}{h}</button>