---
'@rsvelte/cli': patch
---

The compiler now prints a destructuring assignment target named as its key in shorthand, as Svelte does: `for ({ y: y = 1 } of a)` prints `for ({ y = 1 } of a)`.
