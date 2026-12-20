---
'@rsvelte/cli': patch
---

`rsvelte format` no longer refuses a component whose script uses `arguments` in the value of a class field or in a class static block. It keeps a JavaScript script as written there, since Prettier's `babel-ts` parser throws on it, and formats a `lang="ts"` script, as prettier-plugin-svelte does.
