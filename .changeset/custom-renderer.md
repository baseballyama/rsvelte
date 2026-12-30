---
'@rsvelte/cli': patch
'@rsvelte/rsvelte': minor
---

Support svelte's `experimental.customRenderer` option and the `customRenderer` attribute of `<svelte:options>`. The compiler takes `true`, a module or a function that returns one for each file, as svelte does. `rsvelte lint` and `rsvelte typecheck` read the option from the project's Svelte configuration.
