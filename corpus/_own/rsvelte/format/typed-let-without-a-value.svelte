<script lang="ts">
  let { open } = $props();
</script>

{#if open}
  {let v0: string}
  {let v1: a.B}
  {let v2: string[]}
  {let v3: Foo<string>}
  {let v4: Foo<A, B>}
  {let v5: typeof x}
  {let v6: Foo["a"]}
  {let v7: Foo[A | B]}
  {let v8: keyof T}
  {let v9: keyof { a: 1 }}
  {let v10: readonly [A, B]}
  {let v11: 1}
  {let v12: (string)}
  {let v13: ({ a: 1 })}
  {let v14: number | undefined}
  {let v15: A & B}
  {let v16: { a: 1 }}
  {let v17: { a: 1 }[]}
  {let v18: (A | B)[]}
  {let v19: { [K in T]: K }}
  {let v20: () => void}
  {let v21: () => {}}
  {let v22: [a: string]}
  {let v23: []}
  {let v24: A extends B ? C : D}
  {let v25: `a${string}`}
  {let w0: string, w1: { a: 1 }}
  {let w2: { a: 1 }, w3: string}
  {let w4: string = "a"}
{/if}
