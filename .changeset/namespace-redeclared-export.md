---
'@rsvelte/cli': patch
---

`rsvelte compile` refuses a TypeScript namespace that exports a name and declares it again where TypeScript reads the other declaration, instead of reading the namespace's property.
