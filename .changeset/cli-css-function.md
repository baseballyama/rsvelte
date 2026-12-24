---
'@rsvelte/cli': patch
---

The `svelte.compile` plugin of `rsvelte` takes a function for `css`, which gets `{ filename }` and returns `'injected'` or `'external'` for each component.
