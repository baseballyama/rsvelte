---
'@rsvelte/cli': patch
---

`rsvelte typecheck` checks the other files of a project with a file whose name holds a `\` outside Windows, as svelte-check does, instead of failing on every file.
