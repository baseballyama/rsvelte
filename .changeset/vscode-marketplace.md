---
'rsvelte': minor
---

The extension replaces rsvelte Language Tools 0.7 on the Visual Studio Marketplace and Open VSX. It no longer bundles a language server: it runs `rsvelte lsp` from the `@rsvelte/cli` that each workspace folder installs. The settings of 0.7, such as `rsvelte.languageServer.path` and `svelte.plugin.*`, no longer apply.
