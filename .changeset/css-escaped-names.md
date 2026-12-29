---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, a CSS name with an escape that is not hexadecimal, such as `.b\+`, now keeps its backslash, as svelte's parser does. A hexadecimal escape is still decoded.
