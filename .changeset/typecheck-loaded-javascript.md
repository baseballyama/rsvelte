---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` follows TypeScript in which JavaScript components it loads: one that a linked package's own files import is typed with `allowJs`, and one outside the tsconfig's `include` is `any` where both `allowJs` and `noImplicitAny` are off.
