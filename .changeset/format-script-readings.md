---
'@rsvelte/cli': patch
---

`rsvelte format` now reads a component's scripts as prettier-plugin-svelte does in more cases:

- A JSON script (`type="application/ld+json"`, `importmap`) is formatted as JSON, where it was kept as written or refused.
- A script with JSX is formatted, where it was kept as written.
- A nested script or a JSON script with U+0085 or U+200B between tokens is kept as written, as Babel throws on it.
- A JavaScript script that names `arguments` in any class field's value or static block is kept as written, as Babel throws on it.
- A JavaScript script with one of eight more TypeScript errors that Babel throws on is kept as written, where it was refused.
