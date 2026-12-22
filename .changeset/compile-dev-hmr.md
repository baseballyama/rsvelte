---
'@rsvelte/cli': minor
---

The compiler takes `dev: true` for a component or a module, and `hmr: true` for a component, and writes what Svelte writes for them. The `svelte.compile/client-dev`, `svelte.compile/server-dev`, `svelte.compile/client-hmr`, `svelte.compileModule/client-dev` and `svelte.compileModule/server-dev` tasks write those builds.

An `$inspect` outside a statement of its own or a template tag is an error, `inspect_invalid_placement`, as in Svelte 5.62.
