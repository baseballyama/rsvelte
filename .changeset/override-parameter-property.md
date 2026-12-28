---
'@rsvelte/cli': patch
---

`ts.compile` refuses a parameter property marked only `override`, as it refuses one marked `public` or `readonly`, instead of dropping the property.
