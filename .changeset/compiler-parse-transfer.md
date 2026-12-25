---
'@rsvelte/rsvelte': patch
---

`parse` in `@rsvelte/rsvelte/compiler` is faster than `svelte/compiler`'s: the compiler hands the tree to JavaScript as numbers and small tables instead of JSON, and JavaScript builds the same objects from them.
