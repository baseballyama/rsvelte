---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` reads a JavaScript component that TypeScript does not load as svelte-check does. It has the type your `declare module '*.svelte'` declares, or `any`. Checked JavaScript now reports TS7016 for such a component in a comment such as `/** @import C from "./C.svelte" */` too. JavaScript that `checkJs` does not check no longer reports it.
