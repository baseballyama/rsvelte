---
'@rsvelte/cli': patch
'@rsvelte/rsvelte': patch
---

`no-useless-assignment` no longer reports a value that the markup, the other script or the parent of a `$bindable()` prop reads.
