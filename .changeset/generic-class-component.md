---
'@rsvelte/cli': patch
---

`rsvelte typecheck` infers the generics of a class component from the props a tag passes, as svelte-check does. A snippet under `@tanstack/svelte-form`'s `form.Field` now types its parameter, with no TS7006.
