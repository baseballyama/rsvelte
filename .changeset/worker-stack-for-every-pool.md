---
'@rsvelte/cli': patch
---

`rsvelte format`, `rsvelte lint` and `rsvelte lsp` run each file on a worker thread with a deep enough stack. Before, most files larger than about 1 KB got a new stack segment, which the kernel had to map and free again.
