---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. It writes a component's layout straight into the elements oxc's printer reads, instead of building a document first and converting it. The output does not change.
