---
'@rsvelte/cli': patch
---

`rsvelte format` ends a `<style>` where Prettier's Svelte plugin does: at the first `</style>`, even inside a CSS string or comment. It no longer parses the sheet twice. A component with a `</style>` inside its sheet now reports Prettier's error, where the formatter refused it before.
