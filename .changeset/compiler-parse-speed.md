---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`parse` in `@rsvelte/rsvelte/compiler` is faster: it revives the values JSON cannot hold only in a tree that has them, and writes the tree's JSON with less work.
