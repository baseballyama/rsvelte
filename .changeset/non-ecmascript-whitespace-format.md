---
'@rsvelte/cli': patch
---

`rsvelte format` keeps a JavaScript script as written when it has U+0085 or U+200B between two tokens, since Prettier's `babel-ts` parser throws on them, as prettier-plugin-svelte does. A `lang="ts"` script is still formatted.
