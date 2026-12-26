---
'@rsvelte/cli': patch
---

`compileModule` now reads a `.svelte.ts` module with no import or export as module code, as Svelte does, so it rejects `let await`, `let yield` and `delete x` there. It also rejects a name that the module exports twice in the JavaScript left after erasing its types.
