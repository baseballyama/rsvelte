---
'@rsvelte/cli': patch
---

`ts.compile` now keeps the `;` after a `declare function` written with a body, as TypeScript's emit does.
