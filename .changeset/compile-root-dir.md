---
'@rsvelte/cli': patch
---

`compile` now reads `filename` and `rootDir` as svelte does. The component takes its name from the `filename` as written, so `index.svelte` right in `rootDir` takes the name of its folder. An error raised as svelte parses the source, or as it reads its scopes, names the file before `rootDir` shortens it. The `runes` and `css` functions are no longer asked for an error that svelte raises before it asks them.
