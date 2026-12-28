---
'@rsvelte/cli': patch
---

`svelte.lint` reports TypeScript's scanner errors and a private name in an optional chain in source order, before the errors typescript-eslint finds when it checks the tree.
