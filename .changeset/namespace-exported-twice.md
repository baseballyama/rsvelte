---
'@rsvelte/cli': patch
---

Compile a `.svelte.ts` namespace that exports a variable twice, as TypeScript's emit assigns each to the namespace object and declares nothing twice.
