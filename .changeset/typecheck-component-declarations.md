---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` no longer reports TS7016 for an import that reaches the declaration of a package's component, such as `copy.svelte.d.ts`, when the project also reads the component itself. This affected the icons of `@tabler/icons-svelte`.
