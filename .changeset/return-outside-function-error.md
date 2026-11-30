---
'@rsvelte/cli': patch
---

The compiler reports a `return` outside a function at the `return` even when its argument does not parse, as svelte does. Before, it reported the error in the argument.
