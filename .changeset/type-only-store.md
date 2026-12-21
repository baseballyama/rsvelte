---
'@rsvelte/cli': patch
---

The compiler now raises `global_reference_invalid` for a `$name` whose `name` is only a type import, as svelte does, instead of reading it as a store.
