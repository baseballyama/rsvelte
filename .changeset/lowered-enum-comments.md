---
'@rsvelte/cli': patch
---

The compiler now keeps the comments inside an enum or a namespace of a `.svelte.ts` module and drops those that TypeScript's emit leaves out, as Svelte does.
