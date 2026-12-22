---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. It formats a template expression from the tree the component's parse already holds, instead of parsing its text a second time. The output does not change.
