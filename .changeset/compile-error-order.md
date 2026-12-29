---
'@rsvelte/cli': patch
---

`rsvelte compile` reports the errors of a start tag in the order its attributes are written, reports `unexpected_eof` where code ends with the file, and reports a `for await` that needs `experimental.async`, as Svelte does.
