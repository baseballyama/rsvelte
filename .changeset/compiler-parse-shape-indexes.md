---
'@rsvelte/rsvelte': patch
---

`parse` sends the keys of each kind of object once instead of with every tree, which cuts the
instructions that parsing a component with the package takes by about 15%.
