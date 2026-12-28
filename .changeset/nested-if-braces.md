---
'@rsvelte/cli': patch
---

`svelte.compile`, `svelte.compileModule` and `ts.compile` print a nested `if` without an `else` as written, adding braces only where an `else` would otherwise attach to it.
