---
'@rsvelte/cli': patch
---

A `.svelte.js` or `.svelte.ts` module that exports a name nothing declares now fails with `js_parse_error` "Export 'A' is not defined", as Svelte's parser reports it, instead of `export_undefined`.
