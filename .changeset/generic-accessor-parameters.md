---
'@rsvelte/cli': patch
---

`svelte.compile` refuses a `get` or `set` accessor with type parameters and the wrong number of parameters, as Svelte does, and compiles `readonly` on a generic setter.
