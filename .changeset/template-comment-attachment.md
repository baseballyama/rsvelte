---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, comments in a `{@debug}` tag and between a snippet's parameters now attach to the same nodes as in svelte's AST. `{@debug /* c */ a, b}` gives `a` no leading comment, and in `{#snippet s(a, // c` the comment trails `a` instead of leading the next parameter.
