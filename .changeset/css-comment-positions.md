---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, a CSS comment in a declaration's value or an at-rule's prelude now has its `position` in that value, as svelte's parser writes it. Text like a comment inside a string or a `url()` now stays in the value, and is not listed as a comment.
