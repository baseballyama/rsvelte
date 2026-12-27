---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` reads a package's JavaScript component as `any` where `noImplicitAny` is off, as TypeScript does.
