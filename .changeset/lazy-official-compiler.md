---
'@rsvelte/rsvelte': patch
---

`@rsvelte/rsvelte/compiler` starts faster in Node: it loads the official compiler only when a program calls `migrate`, `parseCss`, `preprocess`, `print` or `walk`.
