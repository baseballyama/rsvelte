---
'@rsvelte/cli': minor
---

`rsvelte lsp --typescript-files` reads SvelteKit's route and hooks files with the types `rsvelte typecheck` gives their exports. The event of an untyped `load` then has a type in hover and completion.
