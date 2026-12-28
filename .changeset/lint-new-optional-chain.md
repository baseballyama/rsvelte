---
'@rsvelte/cli': patch
---

`svelte.lint` reports TypeScript's parsing error for an optional chain in what `new` constructs, such as `new a?.b`, in TypeScript's words, naming the expression it constructs.
