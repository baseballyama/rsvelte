---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` accepts enums, namespaces, ambient modules and parameter properties in a TypeScript script that a preprocessor transpiles. That is `vitePreprocess({ script: true })`, `svelte-preprocess`, or no Svelte config at all.
