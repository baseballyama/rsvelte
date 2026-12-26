---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` keeps each text of a component as one token, and `rsvelte lint` splits it into words only when a rule reads them.
