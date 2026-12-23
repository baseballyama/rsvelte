---
'@rsvelte/cli': patch
---

`rsvelte format` formats Svelte files a little faster. It reads a script without `lang="ts"` as TypeScript once, as Prettier's `babel-ts` parser does, instead of reading it as JavaScript and then again as TypeScript. The output does not change.
