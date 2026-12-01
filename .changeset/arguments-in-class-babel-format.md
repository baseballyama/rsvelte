---
'@rsvelte/cli': patch
---

`rsvelte format` now keeps a JavaScript script as written when Babel rejects an `arguments` in a class in it, as prettier-plugin-svelte does. It formatted seven of those shapes before, such as an `accessor` field's value.
