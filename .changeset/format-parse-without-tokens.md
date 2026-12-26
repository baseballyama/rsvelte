---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. Its parse no longer records tokens for a component without JavaScript comments in its markup, since the formatter reads tokens only around those comments. The output does not change.
