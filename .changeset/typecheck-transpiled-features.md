---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`typecheck` accepts enums, namespaces, ambient modules and parameter properties in a TypeScript script that your Svelte config turns into JavaScript first. That is the case with `vitePreprocess({ script: true })`, with `svelte-preprocess`, or with no Svelte config at all.
