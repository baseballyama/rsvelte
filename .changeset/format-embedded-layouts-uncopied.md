---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. It places the layout oxc builds for each script, style sheet and expression in the document as one piece, instead of copying it element by element. The output does not change.
