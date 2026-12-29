---
'@rsvelte/cli': patch
---

A template read through a namespace that holds no values, such as `{A.x}` with `namespace A { export declare const x: number }`, now compiles to static text. The official compiler erases such a namespace and treats the name as a global.
