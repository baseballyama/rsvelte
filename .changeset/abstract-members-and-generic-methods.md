---
'@rsvelte/cli': patch
---

In a `.svelte.ts` module, the compiler now compiles an abstract member with a body and a parameter property with a destructuring pattern, as Svelte does. In a component, it compiles a `declare` or `readonly` method with type parameters.
