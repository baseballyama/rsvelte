---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` loads the JavaScript components TypeScript loads. With `allowJs` a linked package's component keeps its type where the package's own files import it. Without `allowJs` and `noImplicitAny` a component outside `include` is `any`.
