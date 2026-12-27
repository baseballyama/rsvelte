---
'@rsvelte/cli': patch
---

`compileModule` compiles a `.svelte.ts` module with `import type A = B.C`, which TypeScript's emit removes.
