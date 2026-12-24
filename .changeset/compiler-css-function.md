---
'@rsvelte/rsvelte': patch
---

`compile` in `@rsvelte/rsvelte/compiler` takes a function for `css`, which gets `{ filename }` and returns `'injected'` or `'external'`, as `svelte/compiler` does.
