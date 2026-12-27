<script lang="ts">
let a = $state.deep<{ x: number }>({ x: 1 } as any);
class A { #x = $state<number>(1); m(o?: A) { return (o as A)?.#x! + o!?.y!.#x; } }
let b = ($state.deep(a) as any)!;
($state.deep(foo) as any)();
let { c = 1, d: { e } = {} as any }: any = $derived.deep(a);
</script>{b}{c}{e}