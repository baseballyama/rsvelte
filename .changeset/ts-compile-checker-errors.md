---
'@rsvelte/cli': patch
---

`ts.compile` now stops only at errors TypeScript's parser reports, as `transpileModule` does, and keeps decorators and `accessor` fields.
