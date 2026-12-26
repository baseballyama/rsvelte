---
'@rsvelte/cli': patch
---

`ts.compile` now lowers enums and namespaces instead of refusing them, and a `.svelte.ts` module writes them as TypeScript does: `var E;` then `(function (E) { … })(E || (E = {}));`, with a namespace's exports assigned to its parameter.
