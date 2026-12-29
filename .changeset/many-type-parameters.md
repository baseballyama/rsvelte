---
'@rsvelte/cli': patch
---

`parse` now reads long lists of type parameters and type arguments in time linear in their length. A declaration tag with an arrow after a line break, such as `{const f = <A, B>(a: A)` before `=> a`, took quadratic time. So did an `{#each}` block whose expression does not parse.
