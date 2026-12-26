---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

The compiler now rejects a class expression named `eval` or `arguments`, such as `const C = class eval {};`, with `js_parse_error`, as svelte 5.62.0 does.
