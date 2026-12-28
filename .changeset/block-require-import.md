---
'@rsvelte/cli': patch
---

Refuse an `import X = require()` below the top level of a `.svelte.ts` module, as svelte does, instead of dropping it.
