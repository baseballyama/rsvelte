---
'@rsvelte/cli': patch
---

`rsvelte typecheck` no longer reports `check_unmapped` for a component whose `generics` list does not parse, and types such a component as svelte-check does where the list closes its render function before its end.
