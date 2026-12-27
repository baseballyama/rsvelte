---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` reads a component by the declaration beside it, such as `C.svelte.d.ts`, as svelte-check does. Wrong, missing and unknown props of a packaged JavaScript component such as `svelte-fa`'s are now reported.
