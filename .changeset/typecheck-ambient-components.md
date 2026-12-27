---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` gives a JavaScript component that TypeScript does not load the type your `declare module '*.svelte'` declares. Without such a declaration, every name you import from the component is `any`.
