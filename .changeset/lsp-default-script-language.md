---
'@rsvelte/cli': minor
'rsvelte': minor
---

`rsvelte lsp` puts an import in a new `<script>` when a component has none. Before, the import went into the markup and broke it. `svelte.plugin.svelte.defaultScriptLanguage` set to `ts` makes that script TypeScript, for "Extract Component" too.
