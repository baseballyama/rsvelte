---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

The content mapper the packages ship is now `rsvelte-content-mapper`, in place of `rsvelte-svelte-content-mapper`. Native TypeScript reads the documents of every language rsvelte checks through this one program. A configuration that names the old program in the `contentMapper` option of `svelte.check` needs the new name.
