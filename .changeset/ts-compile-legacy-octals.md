---
'@rsvelte/cli': patch
---

`ts.compile` stops at a legacy octal number or escape, such as `010`, `08` or `"\01"`, with the error TypeScript's scanner reports.
