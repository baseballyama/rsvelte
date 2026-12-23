---
'@rsvelte/rsvelte': minor
'@rsvelte/cli': minor
---

`compile` in `@rsvelte/rsvelte/compiler` now takes `css: 'injected'`, which puts the stylesheet in the module as `svelte/compiler` does, and the `svelte.compile` plugin takes `css` and `preserveWhitespace`.
