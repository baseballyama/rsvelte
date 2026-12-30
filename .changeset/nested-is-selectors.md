---
'@rsvelte/cli': patch
---

Fix `:is(...)` and `:where(...)` selectors nested in each other, which took twice as long to compile with every level.
