---
'@rsvelte/cli': patch
---

`rsvelte` reads a `.svelte.js` or `.svelte.ts` module once for all the `compileModule` targets and builds it runs, not once for each of them.
