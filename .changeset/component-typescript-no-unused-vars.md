---
'@rsvelte/cli': patch
---

`rsvelte lint` no longer reports the parameter names of a function type, a method signature or a constructor type in a `lang="ts"` component as unused. In a component, `no-unused-vars` now follows typescript-eslint's rule, as oxlint's own does in a TypeScript file.
