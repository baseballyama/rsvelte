---
'@rsvelte/cli': patch
---

`ts.compile` reads a `static` or `async` method named `constructor` as TypeScript does: in a class with TypeScript in it, it emits the method as the constructor.
