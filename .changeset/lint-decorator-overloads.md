---
'@rsvelte/cli': patch
---

`svelte.lint` reports a parsing error for a decorator on a method without a body, such as an overload or an abstract method, as typescript-eslint does, and runs no rule.
