---
'@rsvelte/cli': patch
---

A `.svelte.ts` module drops an `export { … }` list inside a namespace, as TypeScript's emit does, instead of printing it into the namespace's function. A namespace whose body holds only types and such a list is no longer emitted.
