---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`parse` in `@rsvelte/rsvelte/compiler` is faster again. The compiler writes each script's tree in one pass instead of two, and keeps the shapes of objects from one component to the next.
