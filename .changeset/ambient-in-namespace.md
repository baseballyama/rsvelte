---
'@rsvelte/cli': patch
---

In a `.svelte.ts` module, the compiler no longer refuses an ambient class with a field value inside a namespace, such as `namespace N { declare class C { x = 1 } }`, as Svelte does.
