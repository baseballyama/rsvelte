---
'@rsvelte/cli': patch
---

In the AST that `parse` returns, a CSS name keeps an escape that is not hexadecimal, such as `.b\+`, as svelte's parser does. A hexadecimal escape is still decoded.
