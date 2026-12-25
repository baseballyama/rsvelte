---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` in `@rsvelte/rsvelte/compiler` now leaves out an `{:else}` of `{#each}` that renders nothing, such as one of only whitespace, as `svelte/compiler` does. The client then creates no empty fallback effect.
