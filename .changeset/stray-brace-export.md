---
'@rsvelte/cli': patch
---

`rsvelte typecheck` no longer reports `Cannot find name` at an exported function when a stray `}` closes the component's script before it, as svelte-check does not.
