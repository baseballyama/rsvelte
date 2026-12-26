---
'@rsvelte/cli': patch
---

`compile` and `svelte.parse` report a `js_parse_error` that suggests `lang="ts"` where a JavaScript component parses as TypeScript, as svelte 5.62 does.
