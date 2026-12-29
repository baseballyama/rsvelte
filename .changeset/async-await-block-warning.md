---
'@rsvelte/cli': patch
---

`lint` and `typecheck` report `await_block_deprecated` for an `{#await}` block when the Svelte config turns on `experimental.async`, as Svelte does.
