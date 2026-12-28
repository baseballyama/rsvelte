---
'@rsvelte/cli': patch
---

Read `global {}` without `declare` as svelte does: a component erases one that holds only types, and a `.svelte.ts` module lowers one with values as a namespace named `global`.
