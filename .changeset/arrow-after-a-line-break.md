---
'@rsvelte/cli': patch
---

`parse` and `compile` now end a template expression before an arrow that comes after a line break, as svelte does. So `{(a)` followed by a new line and `=> a}` now fails with `expected_token` where svelte expects the `}`, also in the loose parser, which accepted it before. The same goes for a declaration tag such as `{const f = (a)` and for a typed head: the expression ends before the return type of `(a: T): U` and before the parameters of `<T,>(a)`. In a script, the same arrow fails as svelte's "Unexpected token". When the loose parser reads an expression or a declaration it cannot parse as one without a name, it now keeps the comments svelte read before it failed.
