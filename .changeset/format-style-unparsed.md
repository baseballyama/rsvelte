---
'@rsvelte/cli': patch
---

`rsvelte format` reads a `<style>` the way Prettier's Svelte plugin does: the sheet ends at the first `</style>`, even inside a CSS string or comment, and it is no longer parsed twice. A component with a `</style>` inside its sheet now reports Prettier's error instead of being refused.
