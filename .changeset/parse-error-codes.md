---
'@rsvelte/cli': patch
---

`rsvelte compile` raises Svelte's `unexpected_eof` for a declaration tag that runs to the end of the file. It raises `expected_token` for an attribute value left open at a `/>` that starts a regular expression. Before, both raised `js_parse_error`.
