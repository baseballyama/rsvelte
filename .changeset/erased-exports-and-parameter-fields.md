---
'@rsvelte/cli': patch
---

A module script's `export { Q }` of a type, an ambient declaration or a type-only import now raises `export_undefined`, as Svelte does. A parameter property followed by a class member of the same name now raises `duplicate_class_field`.
