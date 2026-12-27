---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

With `hmr: true`, `compile` for the server writes the `<!---->` after a component that stands alone in its block, as svelte does. Without it, the development server logged a `hydration_mismatch` warning.
