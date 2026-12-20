---
'@rsvelte/cli': patch
---

`rsvelte typecheck` no longer reports `check_unmapped` for a component whose `generics` list does not parse. Where such a list closes the render function, an importer reads the component as svelte-check does.
