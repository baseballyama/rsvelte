---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, more comments attach to the same nodes as in svelte's AST:

- Around a parenthesized expression in a tag, block or attribute, such as `{/* c */ (a)}`, which lost its comment
- Around the expression of a TypeScript `{#each a || b as item}`, and before the one of `{#each a, i}`
- Inside a template literal's `${…}`, a `switch` case, a label, and the type arguments and parameters of a call or function

A comment after the declaration in a tag, such as `{const a = b /* c */}`, is now an error, as in svelte.
