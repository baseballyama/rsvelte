---
'@rsvelte/cli': patch
---

`rsvelte compile` renders a name destructured from `$state()` or `$state.raw()` without an argument, as Svelte does, instead of folding it to empty text.
It also no longer warns `state_referenced_locally` for such a name where Svelte does not.
`rsvelte lint`'s `no-unnecessary-condition` no longer types a destructured name as the whole value it comes from.
