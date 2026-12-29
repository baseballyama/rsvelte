---
'@rsvelte/cli': patch
---

`parse` and `compile` now end a template expression before an arrow that comes after a line break, as svelte does. So `{(a)` followed by a new line and `=> a}` now fails with `expected_token` where svelte expects the `}`, also in the loose parser, which accepted it before. In a script, the same arrow fails as svelte's "Unexpected token". When the loose parser reads an expression it cannot parse as an identifier without a name, it now keeps the comments svelte read before it failed.
