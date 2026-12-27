---
'@rsvelte/rsvelte': patch
---

`compile` in `@rsvelte/rsvelte/compiler` is about 3% faster, and up to 19% faster for a very small component. It now sets up its internal tables once for each process instead of on every call.
