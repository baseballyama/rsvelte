---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

With `allowJs`, `typecheck` gives a JavaScript component of a linked package its own types where a file of that package imports it through `#imports`, `paths` or the package's own name. Before, an import of the component gave `any` or a TS7016 error.
