---
'@rsvelte/cli': patch
---

An enum member inside a function that the code calls at once no longer reads a constant declared after it, as in TypeScript's emit.
