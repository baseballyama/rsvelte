---
'@rsvelte/cli': patch
---

`svelte.lint` reports a parsing error for a property access right after type arguments, such as `a<number>.c`, as typescript-eslint does, and runs no rule.
