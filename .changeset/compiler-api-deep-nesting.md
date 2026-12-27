---
'@rsvelte/rsvelte': patch
---

`compile`, `compileModule` and `parse` of `@rsvelte/rsvelte/compiler` no longer end the Node process on markup or expressions nested thousands of levels deep.
