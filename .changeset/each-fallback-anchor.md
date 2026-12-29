---
'@rsvelte/cli': patch
---

`rsvelte compile` gives an `{#each}` block's `{:else}` that holds only a component, a `{@render}` or a `{@const}` the anchor Svelte gives it, so that it hydrates and mounts in the right place.
A snippet parameter's default in parentheses, such as `{#snippet a(b = (1))}`, is no longer a lazy fallback, and parentheses around a type in the template stay in `parse`'s syntax tree.
`{$inspect(...)}` in a template expression compiles as Svelte compiles it instead of being refused.
