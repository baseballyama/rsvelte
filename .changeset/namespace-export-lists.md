---
'@rsvelte/cli': patch
---

An `export { … }` list inside a namespace now resolves its names as TypeScript's emit does. `ts.compile` and a `.svelte.ts` module erase a namespace whose list names only types, where `ts.compile` refused it before. A `.svelte.ts` module also drops the list instead of printing it into the namespace's function.
