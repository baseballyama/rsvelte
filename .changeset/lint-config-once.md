---
'@rsvelte/cli': patch
---

Make `rsvelte lint` faster in projects with a `svelte.config.*` or `vite.config.*`: it now evaluates each file once per run, not once per component.
