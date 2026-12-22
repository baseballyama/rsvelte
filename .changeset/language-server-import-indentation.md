---
'@rsvelte/cli': patch
'rsvelte': patch
---

The first import that a TypeScript fix of `rsvelte lsp` adds to a component's script is now indented as the script's other lines, as the official Svelte language server indents it.
