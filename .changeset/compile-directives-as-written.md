---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` and `ts.compile` keep the quotes of each directive, as svelte and TypeScript do. In a `.svelte.ts` module, a string that opens a namespace after the type erasure prints as a directive.
