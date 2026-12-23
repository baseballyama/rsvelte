---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. The parse now records which elements are Svelte's regular elements, so the formatter no longer works that out from each name again. It also no longer copies the whole output to put a byte order mark in front. The output does not change.
