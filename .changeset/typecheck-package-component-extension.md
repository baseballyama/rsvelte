---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` finds a component of a package that a script imports when the project has no component of its own. It reported TS2307 for the import.
