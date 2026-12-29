---
'@rsvelte/cli': patch
---

`lint` and `format` are now those of oxlint 1.100 and oxfmt 0.85. `format` keeps a comment next to its code in more places, such as `a || /* note */ b`. Like oxfmt, `format` no longer reads `"svelte": false` as "leave Svelte files alone": list them in `ignorePatterns` instead. `compile` keeps more of the comments of a TypeScript file.
