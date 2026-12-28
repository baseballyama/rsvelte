---
'@rsvelte/cli': patch
---

`svelte.compile` refuses `get m<T>(a)` and `set m<T>()` as Svelte does, counting the parameters once type parameters are present, and compiles `readonly set m<T>(v)`.
