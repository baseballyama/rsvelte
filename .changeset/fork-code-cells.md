---
'@rsvelte/cli': patch
---

`ts.compile` emits a class with a decorated constructor without the decorator, as TypeScript does. A `.svelte.ts` module compiles the modifiers TypeScript's emit drops from an object literal and from `declare get` in a class.
