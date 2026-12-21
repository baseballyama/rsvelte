---
'@rsvelte/cli': patch
---

`rsvelte typecheck` adds Svelte's shims and types to a project without components too, as svelte-check does. An import of a component that does not exist is then TS2307 in such a project as well.
