---
'@rsvelte/cli': patch
---

The compiler keeps CSS nested under `:global(...)` when an element outside the component completes the selector. Before, it dropped rules such as `& > .x`, `& + .x` and `&.x` as unused.
