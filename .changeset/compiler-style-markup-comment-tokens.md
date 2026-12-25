---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

The compiler reads a `<!--` or `-->` in a `<style>` as a CSS token, as Svelte 5.62 does. A `</style>` after a `<!--` now ends the style sheet, and a rule between the two applies.
