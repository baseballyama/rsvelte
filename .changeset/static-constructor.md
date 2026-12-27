---
'@rsvelte/cli': patch
---

`ts.compile` and a `.svelte.ts` module read a `static` or `async` method named `constructor` as TypeScript does: in a class with TypeScript in it, they emit the method as the constructor.
