---
'@rsvelte/cli': patch
---

`svelte.compile` and `svelte.compileModule` read a `declare function` as the body of an `if`, a loop or a label, as Svelte does.
