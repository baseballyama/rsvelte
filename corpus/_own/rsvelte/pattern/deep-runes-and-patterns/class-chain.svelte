<script>
class A {
 #a = $state(0);
 #b = $derived(this.#a);
 #_a = 1;
 #r = $state.raw({});
 d = $derived(later());
 e = $derived.deep({});
 f = $state.deep([]);
 static s = $state.deep({});
 static t = $state.deep();
 constructor(o) { this.x = $state.deep(o); this.#c = $derived.deep({ o }); this.v = $derived(later()); o?.#a; o?.#a.y; this.#a?.z; o?.#b; }
 #c;
 m(o) { o?.#a; o?.#a.b; o?.x.#a; o.y?.().#b; (o?.x).#a; this.#a?.#r; o?.#b(); o?.#r?.q; return o?.#a; }
}
function later() {}
</script>
