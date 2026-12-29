---
'@rsvelte/cli': patch
---

`rsvelte compile`'s parse ends an `{#each}` expression's `loc` where Svelte does in TypeScript. With a loose operator before `as`, as in `a ?? []`, Svelte's `loc` runs to the end of the context.
