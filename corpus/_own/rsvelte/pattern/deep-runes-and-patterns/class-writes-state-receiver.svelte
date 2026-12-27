<script>
let s = $state(new Map());
let p = $derived(s);
class A {
 #a = $state(0);
 #d = $derived(1);
 m() { s.#a += 1; p.#d += 1; s.#a++; p.#d; }
}
function up() { s = 1 }
</script>
