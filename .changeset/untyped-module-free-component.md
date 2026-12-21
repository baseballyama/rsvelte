---
'@rsvelte/cli': patch
---

`rsvelte typecheck` reports TS7016 alone at an import of a JavaScript component that does not parse and exports nothing, as svelte-check does, instead of TS2306.
