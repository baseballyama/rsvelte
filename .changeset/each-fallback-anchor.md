---
'@rsvelte/cli': patch
---

`rsvelte compile` gives the `{:else}` of an `{#each}` that holds only a component, a `{@render}` or a `{@const}` the anchor Svelte gives it.
It no longer makes a snippet parameter's default in parentheses, such as `{#snippet a(b = (1))}`, a lazy fallback.
It compiles `{$inspect(...)}` in a template expression, as Svelte does.
`parse` keeps the parentheses around a type in the template.
