---
'@rsvelte/cli': patch
---

A compiled component's source map now maps each token that starts at the same source position as the one before it, such as `el` in `$.get(el)` or an element's variable in `$.append($$anchor, div)`, as svelte's does.
