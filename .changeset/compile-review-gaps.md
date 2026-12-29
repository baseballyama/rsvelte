---
'@rsvelte/cli': patch
---

`compile` now matches svelte in four more cases. An `each` index that repeats a name of its context is a `declaration_duplicate`. A component whose name starts with `$` takes a `_` before it. The `<svelte:self>` hint names a source without a filename `Self`. The parser reads `<svelte:options customRenderer>`. The compiler refuses it, as svelte does without its experimental option, which rsvelte does not support.
