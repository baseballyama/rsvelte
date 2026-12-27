---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` gives an import of a JavaScript component the type your `declare module '*.svelte'` declares, where TypeScript does not load the component.
