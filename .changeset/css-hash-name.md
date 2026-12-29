---
'@rsvelte/cli': patch
---

A `cssHash` function now gets the component's name as svelte passes it, such as `Button-group` for `Button-group.svelte`, before it becomes an identifier.
