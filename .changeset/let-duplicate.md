---
'@rsvelte/cli': patch
---

`rsvelte compile` raises Svelte's `declaration_duplicate` when two `let:` directives of one element declare the same name. Before, it raised `js_parse_error`.
