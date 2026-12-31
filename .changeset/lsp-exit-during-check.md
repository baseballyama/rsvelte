---
'@rsvelte/cli': patch
---

`rsvelte lsp` stops a type check that still runs when the editor closes it, so it no longer leaves a temporary directory behind.
