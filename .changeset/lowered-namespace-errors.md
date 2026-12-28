---
'@rsvelte/cli': patch
---

Refuse a `.svelte.ts` module whose namespace TypeScript's emit turns into code svelte refuses: an `await` in the namespace's body, or a namespace declared before a class or function of the same name.
