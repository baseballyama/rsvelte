---
'@rsvelte/cli': patch
---

`rsvelte typecheck` now reports the Svelte compiler's errors and warnings in each component, before TypeScript's findings, as svelte-check does. Like svelte-check, it skips a component under `node_modules`, outside the project's directory, or one TypeScript does not load.
