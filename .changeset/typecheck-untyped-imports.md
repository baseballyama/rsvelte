---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` reads an import of an untyped JavaScript component as `any` where it kept a type: a component with `export let`, and a component of a package with `allowJs`. Uses of the import no longer give errors beside its TS7016.
