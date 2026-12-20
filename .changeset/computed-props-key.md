---
'@rsvelte/cli': patch
---

`rsvelte typecheck` types the other props of a `$props()` pattern that has a computed key, as svelte-check does. Before, a TypeScript component reported `check_unsupported` and the check read a JavaScript one as untyped.
