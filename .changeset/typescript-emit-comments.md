---
'@rsvelte/cli': patch
---

A `.svelte.ts` module now drops the comments that TypeScript's emit leaves out. These are the comments in and before erased types, and some comments next to the brackets of bodies, classes, literals and argument lists.
