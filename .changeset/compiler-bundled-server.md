---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

`@rsvelte/rsvelte/compiler` now loads its addon or WebAssembly module in a server build that bundles the package, as Vite's `ssr.noExternal` does, from the installed package.
