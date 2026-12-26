---
'@rsvelte/cli': minor
'rsvelte': minor
---

`rsvelte lsp` now offers a quick fix that silences a Svelte compiler warning. It writes a `svelte-ignore` comment before the element, block or statement that holds the warning, as the official server does.
