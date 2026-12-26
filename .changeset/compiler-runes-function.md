---
'@rsvelte/rsvelte': patch
---

`compile` in `@rsvelte/rsvelte/compiler` takes a function for `runes`. It calls the function with `{ filename }`, as `svelte/compiler` does, and takes `true` or `undefined` as the answer.
