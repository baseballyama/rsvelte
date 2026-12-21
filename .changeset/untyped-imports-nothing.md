---
'@rsvelte/cli': patch
---

`rsvelte typecheck` no longer checks a file that only an untyped package component imports. TypeScript never loads such a component, so svelte-check never reaches what it imports.
