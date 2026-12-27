---
'@rsvelte/rsvelte': patch
---

`compile` and `compileModule` of `@rsvelte/rsvelte/compiler` pass less through the JavaScript engine: one thread compiles a set of components about 10% faster.
