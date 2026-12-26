---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`compile` and `rsvelte lint` decide faster that an element is static when no interactivity schema names it, such as a `div`.
