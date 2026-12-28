---
'@rsvelte/cli': patch
---

`svelte.lint` reports typescript-eslint's parsing error for `declare` or `readonly` on a generic method, which Svelte's compiler accepts.
