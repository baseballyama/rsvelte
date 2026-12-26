---
'@rsvelte/cli': patch
---

`svelte.parse` rejects a component whose script acorn rejects at a word oxc's parser leaves to its checker, such as `yield` as a name or `arguments` in a class field, as `compile` already did.
