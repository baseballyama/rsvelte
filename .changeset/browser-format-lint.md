---
'@rsvelte/rsvelte': minor
---

`@rsvelte/rsvelte/format` and `@rsvelte/rsvelte/lint` now run in a browser. They share one
WebAssembly module, apart from the compiler's, so a page that only compiles downloads no more than
before. `jsPlugins` and `sortTailwindcss` need Node, and give an error in a browser.
