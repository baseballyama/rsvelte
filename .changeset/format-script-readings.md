---
'@rsvelte/cli': patch
---

`rsvelte format` reads each script with the parser prettier-plugin-svelte picks for it:

- It formats JSON and import map scripts.
- It formats a JavaScript script that holds JSX.
- It keeps a nested or JSON script as written where Prettier rejects U+0085 or U+200B in it.
- It keeps a JavaScript script as written where a class field or static block names `arguments`.
- It keeps a script with any of eight more TypeScript errors as written, and no longer refuses it.
- It trims comments and prints a form feed in JSX text as Prettier does.
