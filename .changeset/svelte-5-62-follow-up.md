---
'@rsvelte/rsvelte': patch
'@rsvelte/cli': patch
---

The compiler follows three more changes of Svelte 5.62. `parse` gives a script every HTML comment before it, with its position. A TypeScript class may declare a method's overloads beside a field of the same name. `{@render}` may call a snippet through `apply`, `bind` or `call`.
