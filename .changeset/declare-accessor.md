---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` erases a `declare accessor` member from a `.svelte.ts` module, as TypeScript's emit does, and no longer reports a parse error for it.
