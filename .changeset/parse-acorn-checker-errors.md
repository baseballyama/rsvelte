---
'@rsvelte/cli': patch
---

`svelte.parse` rejects a script that acorn rejects after oxc's parser, such as `yield` as a name, as `compile` already did.
