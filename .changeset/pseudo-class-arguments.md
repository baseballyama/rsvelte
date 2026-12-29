---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, the argument of a pseudo-class such as `:nth-child(2n)` or `:lang(en)` is now the selector list svelte's parser reads, where it was an empty list. An `An+B` followed by `of` now takes the whitespace after the `of`, as svelte's does.
