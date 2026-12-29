---
'@rsvelte/cli': patch
---

`rsvelte compile` reports `declaration_duplicate` for a `{#snippet}` that has the name of a `{let}` or `{@const}` beside it, as Svelte does.
It does so for a function declared twice in a function's body too.
A `{let}` at the top may now have the name of an import, of a type or of the module script.
The content of an element with `let:` may declare the name again.
