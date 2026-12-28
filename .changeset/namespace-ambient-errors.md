---
'@rsvelte/cli': patch
---

Stop reporting an error inside an ambient declaration in a namespace of a `.svelte.ts` module, since TypeScript's emit drops the declaration before svelte reads the module.
