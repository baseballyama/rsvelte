---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. The parse no longer copies each token of a script into the component's token list, since the formatter reads a script's tokens from its program. The output does not change.
