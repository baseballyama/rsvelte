---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` reports TS2665 for a `declare module "…"` that augments an untyped component, as svelte-check does.
