---
'@rsvelte/rsvelte': patch
---

`compile` and `compileModule` of `@rsvelte/rsvelte/compiler` pass less through the JavaScript engine: one thread compiles a set of components 3 to 7% faster.
