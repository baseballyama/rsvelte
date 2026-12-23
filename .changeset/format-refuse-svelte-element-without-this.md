---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`rsvelte format` now refuses a `<svelte:element>` without a `this` value, with svelte's `svelte_element_missing_this` error, as prettier-plugin-svelte does. The parser raises the error, so compile, check and lint report it where svelte's parser does, and the language server still folds the document and lists its symbols.
