---
'@rsvelte/cli': patch
---

`rsvelte compile` renders a name destructured from `$state()` or `$state.raw()` without an argument, as Svelte does, instead of folding it to empty text.
