---
'@rsvelte/cli': patch
---

`rsvelte typecheck` no longer reports TS2305, TS2614, TS2724 or TS1192 at an import of a JavaScript component that TypeScript reads as untyped. Like svelte-check, it reports TS7016 there alone.
