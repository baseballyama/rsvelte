<script>
class A {
 #a = $state(0);
 #r = $state.raw();
 #d = $derived(1);
 #e = $derived.deep({});
 constructor(o) { this.#a += 1; this.#a ||= {}; o.#a = {}; o.p.#a++; this.#a++; this.#d = 2; [this.#a, this.#d] = o; }
 m(o, k) { this.#a = {}; this.#a += {}; this.#a ??= {}; o.#a = 1; o.#a -= 1; o.f().#a += 1; o.f().#a ??= {}; o.f().#r ??= {}; o.f().#d = 1; o.f().#d += 1; o.f().#d ||= k(); this.#d = null; this.#d += 1; this.#d ??= k(); this.#d++; --o.f().#d; o.f().#a++; --o.#a; o.#e = {}; o.#e &&= {}; o.f().#e &&= {}; ({ x: o.f().#a, y: this.#d = k() } = o); }
}
</script>
