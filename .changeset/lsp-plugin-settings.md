---
'@rsvelte/cli': minor
'rsvelte': minor
---

`rsvelte lsp` now follows the `svelte.plugin.*` settings of the official Svelte extension, which turn single features off, such as `svelte.plugin.css.hover.enable`. `svelte.plugin.svelte.compilerWarnings` hides a compiler warning or shows it as an error. A change of these settings, or of the editor's TypeScript settings, now takes effect in Visual Studio Code without a restart.
