---
'@rsvelte/cli': patch
---

`rsvelte format` no longer splits each text of a component into words, which only lint reads. A component made of markup, such as one with large inline SVG, formats about a third faster.
