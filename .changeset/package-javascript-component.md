---
'@rsvelte/cli': patch
---

`rsvelte typecheck` reports TS7016 at an import of a JavaScript component inside a package's `node_modules`, as svelte-check does. Such a file is no document of the run, so the check reads its scripts to tell its language.
