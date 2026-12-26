---
'@rsvelte/rsvelte': minor
'@rsvelte/cli': minor
---

`rsvelte lint`, `rsvelte lsp` and `lint()` now run the JS plugins of `jsPlugins` with `node`, as oxlint does. Before, they ignored the option without a word. A plugin that does not load fails the run. So does a plugin named `svelte`, the name of the built-in rules: give it an alias.

The rules of oxlint now read a `<script lang="ts">` without an import or export as a module, as Svelte does.
