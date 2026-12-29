---
'@rsvelte/cli': patch
---

A component whose name only an ambient declaration or an enum member has keeps its function's name, as Svelte's scopes drop both; a read of one still takes the name, as Svelte resolves it to no binding.
