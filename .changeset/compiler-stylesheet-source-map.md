---
'@rsvelte/rsvelte': minor
'@rsvelte/cli': minor
---

`compile` in `@rsvelte/rsvelte/compiler` now returns the source map of the stylesheet as `css.map`, the one `svelte/compiler` returns, with a preprocessor's map merged under it. `rsvelte lsp` gives it in its answer to `$/getCompiledCode`.
