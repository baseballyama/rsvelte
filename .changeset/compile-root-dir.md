---
'@rsvelte/cli': patch
---

`compile` now reads `filename` and `rootDir` as svelte does. The component takes its name from the `filename` as written, so `index.svelte` right in `rootDir` takes the name of its folder. A report raised before svelte checks the names in the source names the file before `rootDir` shortens it. The `runes` and `css` functions are no longer asked for an error that svelte raises before it asks them. They are not asked either for an option that `<svelte:options>` sets.
