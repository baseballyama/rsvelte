---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` reports TS7016 where a type names an untyped component with `import("…")`, as svelte-check does.
