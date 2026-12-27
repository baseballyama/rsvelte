---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` reports no TS7016 for the import of an untyped component that `@ts-ignore`, `@ts-expect-error` or `@ts-nocheck` silences.
