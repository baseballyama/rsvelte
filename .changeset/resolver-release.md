---
'@rsvelte/cli': patch
---

`rsvelte` resolves imports with oxc_resolver 11.25.1, which reads a tsconfig's `include`, `exclude`, `extends` and project references as TypeScript does.
