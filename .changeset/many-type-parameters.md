---
'@rsvelte/cli': patch
---

`parse` now reads long lists of type parameters and type arguments in time linear in their length. A declaration tag with an arrow after a line break, such as `{const f = <A, B>(a: A)` before `=> a`, took quadratic time. So did an `{#each}` block whose expression does not parse.

A comment after the source of `import(a /* c */, {})` no longer breaks the syntax tree in TypeScript. The loose parser now reads `{const f = f(c), g = (a)` before a line break and `=>}` as svelte does.
